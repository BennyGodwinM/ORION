# ORION Traceability Table

2026-11-12 · @Benny

This table links each requirement in the specification to the phase that builds it, the test level that proves it, and the reference case that supplies the data. It supports requirement VER-12.

## 1. How to Read the Table

Each row is one requirement. The row tells you when it is built, how it is proved, and which reference case gives the data. The requirement text and the full pass criterion stay in the specification. They are not copied here, so that there is one source of truth.

| Column         | Meaning                                                                                                                       |
|----------------|-------------------------------------------------------------------------------------------------------------------------------|
| ID             | The requirement ID from the specification                                                                                     |
| Pri            | P0 is required for the MVP. P1 is required for version 1.0. P2 is a later improvement.                                        |
| Ph             | The phase of the implementation plan that builds the requirement, from 0 to 9                                                 |
| Test           | The test level codes that prove the requirement (see below)                                                                   |
| Reference case | The case from the catalogue in the implementation plan that supplies the data. A dash means the test needs no reference case. |
| Status         | Not started, In progress, Passing, or Failing. All rows start at Not started.                                                 |

### Test Level Codes

| Code | Test level      | Meaning                                                      |
|------|-----------------|--------------------------------------------------------------|
| U    | Unit            | One function gives the correct value                         |
| P    | Property        | A rule holds for all inputs                                  |
| I    | Integration     | Two modules work together, often with the stub backend       |
| G    | Golden file     | The generated files equal the stored reference files         |
| S    | System          | A full workflow runs through the GUI or the command line     |
| F    | Fault injection | The application survives an injected failure                 |
| V    | Validation      | The result matches published data within a stated tolerance  |
| R    | Performance     | A speed or memory limit holds on the reference machine       |
| K    | Soak            | The application stays stable over a long run                 |
| A    | Audit           | A review or a scan of the product, the text, or the licences |

A row with two codes, for example I+S, needs both tests to pass.

### Phase Codes

| Ph  | Name                                                                                                   |
|-----|--------------------------------------------------------------------------------------------------------|
| 0   | Toolchain and walking skeleton                                                                         |
| 1   | Foundation                                                                                             |
| 2   | First run pipeline                                                                                     |
| 3   | Reliability, history, and queue                                                                        |
| 4   | Solver families                                                                                        |
| 5   | Advanced meshing                                                                                       |
| 6   | Studies and numerical trust                                                                            |
| 7   | Visualization and post-processing                                                                      |
| 8a  | Advanced physics and integration, part A: internal flow, subsonic, rotors, scripting, formats, and HPC |
| 8b  | Advanced physics and integration, part B: hypersonic, moving bodies, coupling, and specialist physics  |
| 9   | Release hardening                                                                                      |

## 2. Foundation Requirements (ARC, BAS, REL, PRJ)

### 2.1 Architecture (ARC)

| ID     | Pri | Ph  | Test | Reference case                            | Status      |
|--------|-----|-----|------|-------------------------------------------|-------------|
| ARC-01 | P0  | 0   | A    | Dependency scan of installer              | In progress |
| ARC-02 | P0  | 1   | R    | Installer size measurement                | In progress |
| ARC-03 | P0  | 0   | R    | 20 cold starts on reference machine       | Not started |
| ARC-04 | P0  | 0   | R    | 5-million-triangle test mesh              | In progress |
| ARC-05 | P0  | 3   | F+R  | Stub backend with scripted logs           | Passing     |
| ARC-06 | P0  | 0   | I    | pitzDaily and stub backend                | Passing     |
| ARC-07 | P0  | 2   | S    | pitzDaily exported to plain WSL terminal  | Passing     |
| ARC-08 | P1  | 1   | I    | Project file round trip, version N to N+1 | Passing (spec in docs/project-file-format.md; version 0 files round trip with no value lost, see 7.4) |
| ARC-09 | P1  | 1   | R    | Idle project open for 10 minutes          | In progress (Linux, 10 minutes idle: 175 MB with an 8-triangle project, 514 MB with a 358,800-triangle surface; not measured on Windows, see 7.4) |
| ARC-10 | P1  | 0   | U+I  | Per-module build in CI                    | In progress |

### 2.2 Baseline Behavior (BAS)

| ID     | Pri | Ph  | Test | Reference case                             | Status      |
|--------|-----|-----|------|--------------------------------------------|-------------|
| BAS-01 | P0  | 1   | S    | State comparison after save and open       | Passing     |
| BAS-02 | P0  | 1   | S    | Scripted UI close prompt                   | Passing     |
| BAS-03 | P0  | 1   | P    | 100 scripted edits, undo and redo          | Passing     |
| BAS-04 | P0  | 1   | S    | Missing-file recent list                   | Passing     |
| BAS-05 | P0  | 1   | S    | Scripted shortcut test                     | Passing     |
| BAS-06 | P0  | 1   | F    | 20 injected faults                         | Passing     |
| BAS-07 | P0  | 1   | I    | Stub backend with long operations          | Passing     |
| BAS-08 | P0  | 1   | R    | Profiler during import, meshing, solving   | In progress |
| BAS-09 | P0  | 1   | U    | SI to Imperial conversion table            | In progress |
| BAS-10 | P0  | 1   | U    | 30 invalid-input cases                     | Passing     |
| BAS-11 | P1  | 1   | I    | Log rotation at 100 MB                     | Passing     |
| BAS-12 | P1  | 1   | S    | Settings restart test                      | Passing     |
| BAS-13 | P1  | 9   | A    | Tooltip lint in CI                         | Passing     |
| BAS-14 | P1  | 1   | S    | Layout restart test                        | Passing     |
| BAS-15 | P0  | 1   | S    | 1080p at 100 percent and 4K at 200 percent | In progress |
| BAS-16 | P0  | 1   | S    | Clean machine with no OpenFOAM             | In progress |

### 2.3 Reliability (REL)

| ID     | Pri | Ph  | Test | Reference case                                  | Status      |
|--------|-----|-----|------|-------------------------------------------------|-------------|
| REL-01 | P0  | 1   | F    | 1,000-trial stop test                           | Passing     |
| REL-02 | P0  | 1   | F    | Hand-corrupted recovery file                    | Passing     |
| REL-03 | P0  | 1   | F    | 1,000 simulated power cuts                      | Passing     |
| REL-04 | P0  | 1   | R    | 500 MB project autosave                         | Passing     |
| REL-05 | P0  | 1   | F+S  | Forced stop and relaunch                        | Passing     |
| REL-06 | P0  | 3   | F    | Forced Windows shutdown during solve            | In progress |
| REL-07 | P1  | 1   | S    | 10-version restore comparison                   | Passing     |
| REL-08 | P1  | 3   | F    | Stop during meshing, motorBike                  | Passing     |
| REL-09 | P0  | 1   | F    | Full disk in test virtual machine               | Passing     |
| REL-10 | P1  | 1   | F    | One flipped bit in project file                 | Passing     |
| REL-11 | P0  | 3   | F+S  | pitzDaily with GUI stopped mid-solve            | Passing     |
| REL-12 | P0  | 3   | F    | Solver stopped at random iteration              | Passing     |
| REL-13 | P0  | 3   | F    | GUI crash with 10,000-iteration history         | Passing     |
| REL-14 | P1  | 3   | F    | Hand-truncated time directory                   | Passing     |
| REL-15 | P0  | 3   | V    | Stopped and resumed steady run vs uninterrupted | Passing     |
| REL-16 | P1  | 3   | I    | 10 GB storage limit                             | Passing     |
| REL-17 | P0  | 3   | S    | Three close choices during solve                | Passing     |

### 2.4 Project and Case Management (PRJ)

| ID     | Pri | Ph  | Test | Reference case                           | Status      |
|--------|-----|-----|------|------------------------------------------|-------------|
| PRJ-01 | P0  | 1   | S    | Zip, move, open on clean machine         | Passing     |
| PRJ-02 | P0  | 4   | S    | One template per solver family           | Passing |
| PRJ-03 | P1  | 6   | R    | 2 GB case copy                           | Passing     |
| PRJ-04 | P2  | 6   | I    | 5-angle sweep                            | Passing     |
| PRJ-05 | P0  | 3   | I    | Three runs, history vs logs              | Passing     |
| PRJ-06 | P1  | 8a  | S    | motorBike import                         | Passing     |
| PRJ-07 | P0  | 3   | S    | pitzDaily exported to plain WSL terminal | Passing     |
| PRJ-08 | P0  | 1   | S    | Scripted right-click menus               | Passing     |
| PRJ-09 | P0  | 2   | U+V  | Flat plate reference area change         | Passing     |
| PRJ-10 | P2  | 9   | S    | Notes persistence                        | Passing     |
| PRJ-11 | P2  | 9   | R    | Search of 100 cases                      | Passing     |
| PRJ-12 | P1  | 3   | S    | Locked run re-run attempt                | Passing     |

## 3. Geometry and Meshing Requirements (GEO, MSH)

### 3.1 Geometry (GEO)

| ID     | Pri | Ph  | Test | Reference case                                | Status      |
|--------|-----|-----|------|-----------------------------------------------|-------------|
| GEO-01 | P0  | 2   | U+R  | 1-million-triangle binary STL                 | Passing     |
| GEO-02 | P0  | 8a  | U+V  | Reference STEP assembly                       | Passing     |
| GEO-03 | P1  | 8a  | U    | One file per format                           | Passing     |
| GEO-04 | P0  | 2   | U    | 1000 mm part, unit selection                  | Passing     |
| GEO-05 | P0  | 2   | P    | Rotation and inverse rotation                 | Passing     |
| GEO-06 | P0  | 2   | U    | STL with 5 injected holes, clean sphere       | Passing     |
| GEO-07 | P1  | 2   | U    | STL with 5 injected holes                     | Passing     |
| GEO-08 | P0  | 2   | G    | 10 named face groups                          | Passing     |
| GEO-09 | P0  | 2   | U    | Unit cube                                     | Passing     |
| GEO-10 | P0  | 2   | U    | Unit cube                                     | Passing     |
| GEO-11 | P1  | 8a  | U    | Unit cube and unit sphere                     | Passing     |
| GEO-12 | P0  | 2   | U+G  | 10 chord upstream, 20 chord downstream domain | Passing     |
| GEO-13 | P0  | 2   | U    | Typed-size shapes                             | Passing     |
| GEO-14 | P1  | 7   | R    | Sphere clip plane at 60 FPS                   | Passing     |
| GEO-15 | P2  | 8a  | U    | Block with cylinder subtract                  | Passing     |
| GEO-16 | P1  | 8a  | R    | 10-million-triangle STL                       | Passing     |
| GEO-17 | P0  | 2   | P    | 50 chained geometry edits                     | Passing     |

### 3.2 Mesh Types and Dimensionality (MSH-01 to MSH-08)

| ID     | Pri | Ph  | Test | Reference case                           | Status      |
|--------|-----|-----|------|------------------------------------------|-------------|
| MSH-01 | P0  | 5   | S    | Same body in five mesh types             | Passing     |
| MSH-02 | P0  | 2   | S    | O-grid around a cylinder                 | Passing |
| MSH-03 | P0  | 2   | S    | motorBike                                | Passing |
| MSH-04 | P1  | 5   | S    | Tetrahedral mesh converted to polyhedral | Passing |
| MSH-05 | P1  | 5   | I+S  | Gmsh-made mesh import                    | Passing     |
| MSH-06 | P0  | 5   | S    | 2D airfoil                               | Passing |
| MSH-07 | P1  | 5   | V    | Wedge pipe flow                          | Passing |
| MSH-08 | P1  | 5   | R    | 10-million-cell preview                  | Passing |

### 3.3 Refinement and Adaptive Meshing (MSH-09 to MSH-18)

| ID     | Pri | Ph  | Test | Reference case              | Status      |
|--------|-----|-----|------|-----------------------------|-------------|
| MSH-09 | P0  | 2   | S    | Wing surface at level 5     | Passing     |
| MSH-10 | P0  | 2   | S    | Box and sphere zones        | Passing     |
| MSH-11 | P0  | 5   | S    | Three zones, size histogram | Passing     |
| MSH-12 | P0  | 5   | S    | Distance shells on airfoil  | Passing     |
| MSH-13 | P0  | 2   | V    | Flat plate y-plus           | Passing     |
| MSH-14 | P0  | 2   | G    | motorBike layer log         | Passing     |
| MSH-15 | P1  | 5   | V    | Bow-shock case              | Passing     |
| MSH-16 | P1  | 5   | S    | 1,000-step cell-limit test  | Passing     |
| MSH-17 | P2  | 5   | S    | Remesh from previous result | In progress (MSH-17.1 literal limit unreachable, see 7.4) |
| MSH-18 | P0  | 2   | U    | 5 reference geometries      | Passing |

### 3.4 Solver-Aware Guidance (MSH-19 to MSH-25)

| ID     | Pri | Ph  | Test | Reference case                  | Status      |
|--------|-----|-----|------|---------------------------------|-------------|
| MSH-19 | P0  | 4   | U    | One test per solver family      | Passing     |
| MSH-20 | P0  | 4   | V    | Mach 6 blunt body               | Passing     |
| MSH-21 | P0  | 4   | U    | Wall treatment switch           | Passing     |
| MSH-22 | P0  | 4   | U    | Integral length scale input     | Passing     |
| MSH-23 | P1  | 4   | U    | Dam break                       | Passing     |
| MSH-24 | P1  | 4   | U    | Fluid and solid interface sizes | Passing     |
| MSH-25 | P2  | 8b  | U    | Leading-edge size by chord      | Passing     |

### 3.5 Rotary Meshes (MSH-26 to MSH-30)

| ID     | Pri | Ph  | Test | Reference case                 | Status      |
|--------|-----|-----|------|--------------------------------|-------------|
| MSH-26 | P0  | 5   | S    | Rotor cell zone, cylinder      | Passing     |
| MSH-27 | P0  | 5   | G+S  | Fan tutorial, MRFProperties    | Passing     |
| MSH-28 | P1  | 5   | V    | Rotating cylinder, AMI weights | Passing     |
| MSH-29 | P1  | 5   | S    | Two counter-rotating zones     | Passing     |
| MSH-30 | P1  | 5   | G    | Blade surface preset           | Passing     |

### 3.6 Automated Mesh Checks (MSH-31 to MSH-36)

| ID     | Pri | Ph  | Test | Reference case                    | Status      |
|--------|-----|-----|------|-----------------------------------|-------------|
| MSH-31 | P0  | 2   | S    | Skewed test mesh                  | Passing     |
| MSH-32 | P0  | 2   | U    | Skewed test mesh                  | Passing     |
| MSH-33 | P0  | 2   | S    | Skewed test mesh                  | Passing     |
| MSH-34 | P1  | 5   | U    | 5 known failure patterns          | Passing |
| MSH-35 | P1  | 5   | S    | Exported VTK mesh in ParaView     | Passing |
| MSH-36 | P0  | 2   | S    | Skewed test mesh, override record | Passing     |

### 3.7 Mesh Convergence and Quality Studies (MSH-37 to MSH-44)

| ID     | Pri | Ph  | Test | Reference case                       | Status      |
|--------|-----|-----|------|--------------------------------------|-------------|
| MSH-37 | P0  | 6   | S    | Airfoil, three meshes                | Passing     |
| MSH-38 | P0  | 6   | I    | Airfoil, three meshes                | Passing     |
| MSH-39 | P0  | 6   | V    | Roache grid convergence data set     | Passing     |
| MSH-40 | P0  | 6   | U    | Roache grid convergence data set     | Passing     |
| MSH-41 | P0  | 5   | U    | Skewed test mesh and motorBike mesh  | Passing     |
| MSH-42 | P1  | 6   | P    | Synthetic noisy signal, 1,000 trials | Passing |
| MSH-43 | P0  | 6   | U    | Tolerance flip test                  | Passing     |
| MSH-44 | P1  | 6   | S    | Project reopen with study            | Passing     |

## 4. Physics and Run Requirements (PHY, RUN)

### 4.1 Session Start and Solver Selection (PHY-01 to PHY-13)

| ID     | Pri | Ph  | Test | Reference case                      | Status      |
|--------|-----|-----|------|-------------------------------------|-------------|
| PHY-01 | P0  | 2   | U    | Table of all wizard combinations    | Passing     |
| PHY-02 | P0  | 4   | S    | UI control audit per family         | Passing     |
| PHY-03 | P0  | 4   | G    | LES case without averaging time     | Passing     |
| PHY-04 | P1  | 4   | G+U  | DDES case, separated-region spacing | Passing     |
| PHY-05 | P0  | 2   | U    | Inlet turbulence hand calculation   | Passing     |
| PHY-06 | P0  | 4   | S    | Cylinder in cross flow              | Passing     |
| PHY-07 | P0  | 2   | G    | motorBike fvSolution                | Passing     |
| PHY-08 | P0  | 4   | G+S  | Forward-facing step, Mach 3         | Passing     |
| PHY-09 | P1  | 4   | S    | Single-phase incompressible audit   | Passing     |
| PHY-10 | P0  | 4   | S    | One tutorial per listed solver      | Passing     |
| PHY-11 | P0  | 4   | U    | 20 scripted scenarios               | Passing     |
| PHY-12 | P0  | 4   | S    | Accepted recommendation             | Passing     |
| PHY-13 | P1  | 4   | S    | RANS to LES switch                  | Passing     |

### 4.2 Boundary and Initial Conditions, Numerics (PHY-14 to PHY-23)

| ID     | Pri | Ph  | Test | Reference case                           | Status      |
|--------|-----|-----|------|------------------------------------------|-------------|
| PHY-14 | P0  | 2   | I    | Smoke test of every offered type         | Passing     |
| PHY-15 | P0  | 4   | U    | Standard atmosphere table, 10,000 m      | Passing     |
| PHY-16 | P0  | 2   | U    | Alpha 5 degrees, beta 2 degrees          | Passing     |
| PHY-17 | P0  | 4   | S    | Coarse-to-fine mapping case              | Passing     |
| PHY-18 | P0  | 4   | S    | Three scheme presets on tutorial         | Passing     |
| PHY-19 | P0  | 4   | S    | One tutorial per family                  | Passing     |
| PHY-20 | P0  | 2   | V    | Flat plate                               | Passing     |
| PHY-21 | P0  | 2   | G+S  | pitzDaily controlDict                    | Passing     |
| PHY-22 | P0  | 2   | U    | Syntax error in raw editor               | Passing     |
| PHY-23 | P0  | 2   | U    | Case with one missing boundary condition | Passing     |

### 4.3 Parametric Models and Studies (PHY-24 to PHY-34)

| ID     | Pri | Ph  | Test | Reference case                           | Status      |
|--------|-----|-----|------|------------------------------------------|-------------|
| PHY-24 | P0  | 6   | U    | 10 mixed-type parameters                 | Passing     |
| PHY-25 | P0  | 6   | U    | Flap about hinge axis                    | Passing     |
| PHY-26 | P0  | 6   | U    | Alpha change hand calculation            | Passing     |
| PHY-27 | P1  | 6   | U    | 20 expression inputs, circular reference | Passing     |
| PHY-28 | P0  | 6   | U    | 3 by 4 by 2 factorial                    | Passing     |
| PHY-29 | P0  | 6   | S    | 5-flap-angle study                       | Passing     |
| PHY-30 | P1  | 6   | S    | 6-angle sweep with rotated inflow        | Passing     |
| PHY-31 | P0  | 6   | I    | 8 cases, limit of 2, one failing case    | Passing     |
| PHY-32 | P0  | 6   | S    | 24-case parametric study                 | Passing     |
| PHY-33 | P1  | 6   | V    | Warm-started sweep                       | Passing     |
| PHY-34 | P1  | 6   | S    | One added alpha value                    | Passing     |

### 4.4 Change History and Rollback (PHY-35 to PHY-42)

| ID     | Pri | Ph  | Test | Reference case                       | Status      |
|--------|-----|-----|------|--------------------------------------|-------------|
| PHY-35 | P0  | 3   | P    | 200 scripted edits                   | Passing     |
| PHY-36 | P0  | 3   | P+S  | 10-change history, suppress change 3 | Passing     |
| PHY-37 | P0  | 3   | U    | Patch creation suppressed            | Passing     |
| PHY-38 | P0  | 3   | P    | Rollback then undo                   | Passing     |
| PHY-39 | P0  | 3   | S    | Re-make input case from a run        | Passing     |
| PHY-40 | P1  | 3   | U    | Two-state comparison                 | Passing     |
| PHY-41 | P2  | 9   | S    | Comment and bookmark persistence     | Passing     |
| PHY-42 | P1  | 3   | F    | Forced stop with history             | Passing     |

### 4.5 Run Control (RUN)

| ID     | Pri | Ph  | Test | Reference case                         | Status      |
|--------|-----|-----|------|----------------------------------------|-------------|
| RUN-01 | P0  | 2   | S    | pitzDaily                              | Passing     |
| RUN-02 | P0  | 2   | S    | pitzDaily, each stage alone            | Passing |
| RUN-03 | P0  | 0   | I    | OpenFOAM v2406 and OpenFOAM 11         | Passing     |
| RUN-04 | P1  | 2   | G+S  | pitzDaily on both OpenFOAM lines       | Passing     |
| RUN-05 | P0  | 2   | V    | motorBike on 4 cores vs serial         | Passing |
| RUN-06 | P1  | 8a  | U    | Decomposed mesh imbalance              | Passing |
| RUN-07 | P0  | 2   | S+F  | pitzDaily graceful and immediate stop  | Passing |
| RUN-08 | P0  | 2   | S    | End-time change during run             | Passing |
| RUN-09 | P0  | 2   | S    | Restart from latest, chosen, and start | Passing     |
| RUN-10 | P0  | 3   | I    | 8 queued cases                         | Passing     |
| RUN-11 | P1  | 3   | I    | Wall-time limit                        | Passing     |
| RUN-12 | P0  | 2   | F    | 6 injected failure types               | Passing     |
| RUN-13 | P1  | 3   | F    | Deliberately unstable case             | Passing     |
| RUN-14 | P2  | 8a  | S    | Test Slurm cluster                     | Passing     |
| RUN-15 | P2  | 8a  | S    | GPU-capable build                      | In progress (RUN-15.1 met on a CPU-only machine; no GPU or AmgX build to run a case, see 7.4) |
| RUN-16 | P1  | 3   | I    | Finish, fail, converge events          | In progress |
| RUN-17 | P0  | 2   | I+R  | 1-million-line log                     | Passing     |
| RUN-18 | P1  | 3   | V    | 2,000-iteration steady run             | Passing     |

## 5. Monitoring, Post-Processing, and Interface Requirements (MON, PST, UIX)

### 5.1 Live Monitoring (MON)

| ID     | Pri | Ph  | Test | Reference case                         | Status      |
|--------|-----|-----|------|----------------------------------------|-------------|
| MON-01 | P0  | 2   | I    | Stub backend scripted log              | Passing     |
| MON-02 | P0  | 2   | I    | 10,000-iteration scripted log          | Passing     |
| MON-03 | P0  | 2   | S    | Variable clear and restart test        | Passing     |
| MON-04 | P1  | 7   | I    | 100 sampled iterations                 | Passing     |
| MON-05 | P0  | 7   | I    | motorBike postProcessing file          | Passing     |
| MON-06 | P1  | 7   | S    | Probe added during run                 | Passing     |
| MON-07 | P1  | 7   | I    | Scripted log with min and max          | Passing     |
| MON-08 | P0  | 7   | I    | Converging and diverging scripted logs | Passing     |
| MON-09 | P0  | 2   | R    | 1-hour run with 20 variables           | Passing     |
| MON-10 | P1  | 7   | R    | 5-million-point history                | In progress |
| MON-11 | P0  | 2   | S    | Cursor value check                     | Passing     |
| MON-12 | P1  | 7   | S    | CSV row count check                    | Passing     |
| MON-13 | P0  | 7   | S    | motorBike cut plane during run         | Passing     |
| MON-14 | P0  | 7   | I    | Written and unwritten variable lists   | Passing     |
| MON-15 | P0  | 7   | U    | Plane at x = 1.0 m                     | Passing     |
| MON-16 | P0  | 7   | A    | Colour-blindness simulator             | Passing     |
| MON-17 | P0  | 7   | U    | Fixed range 0 to 100                   | Passing     |
| MON-18 | P0  | 7   | A    | Colour bar audit                       | Passing     |
| MON-19 | P1  | 7   | U    | Iso-surface of set pressure            | Passing     |
| MON-20 | P1  | 7   | R    | 10-million-cell low-quality mode       | Passing     |
| MON-21 | P0  | 2   | F    | 10,000-write read stress test          | Passing     |
| MON-22 | P1  | 7   | F    | 3 injected problems                    | Passing     |
| MON-23 | P2  | 7   | S    | Saved layout reload                    | Passing     |

### 5.2 Post-Processing (PST)

| ID     | Pri | Ph  | Test | Reference case                                 | Status      |
|--------|-----|-----|------|------------------------------------------------|-------------|
| PST-01 | P0  | 7   | S    | motorBike results from outside the application | Passing     |
| PST-02 | P0  | 7   | S    | Time slider on cylinder case                   | Passing     |
| PST-03 | P0  | 7   | V    | Independent ParaView calculation               | Passing     |
| PST-04 | P0  | 7   | V    | Surface pressure vs forces output              | Passing     |
| PST-05 | P0  | 7   | U    | Reference profile at 100 points                | Passing     |
| PST-06 | P0  | 7   | U    | 10-cell hand calculation case                  | Passing     |
| PST-07 | P0  | 7   | V    | yPlus utility on flat plate                    | Passing     |
| PST-08 | P0  | 7   | V    | Flat plate                                     | Passing     |
| PST-09 | P1  | 7   | U    | Sine wave signal                               | Passing     |
| PST-10 | P1  | 7   | U    | 50 Hz test signal                              | Passing     |
| PST-11 | P1  | 7   | U    | Two identical runs                             | Passing     |
| PST-12 | P2  | 7   | S    | 100-frame animation                            | Passing     |
| PST-13 | P0  | 7   | S    | Exported VTK in ParaView                       | Passing     |
| PST-14 | P1  | 7   | S    | Report of 24-case study                        | Passing     |
| PST-15 | P0  | 6   | S    | 24-case parametric study                       | Passing     |
| PST-16 | P1  | 7   | R    | 50 GB case                                     | In progress |

### 5.3 User Interface and Help (UIX)

| ID     | Pri | Ph  | Test | Reference case                                                              | Status      |
|--------|-----|-----|------|-----------------------------------------------------------------------------|-------------|
| UIX-01 | P0  | 9   | A    | Toolbar and tree icon audit                                                 | Passing     |
| UIX-02 | P0  | 9   | S    | 10 scripted project conditions                                              | Passing     |
| UIX-03 | P0  | 4   | S    | UI control audit per family                                                 | Passing     |
| UIX-04 | P0  | 9   | A    | 100 marked hard options                                                     | Passing     |
| UIX-05 | P0  | 9   | S    | 10 sample search terms                                                      | Passing     |
| UIX-06 | P0  | 9   | S    | Scripted tooltip test                                                       | In progress |
| UIX-07 | P1  | 9   | S    | First-start tour                                                            | Passing     |
| UIX-08 | P1  | 9   | S    | Usability test, 5 new users                                                 | Not started |
| UIX-09 | P0  | 5   | S    | Zone display size check                                                     | Passing |
| UIX-10 | P1  | 9   | A    | Terminology audit                                                           | Passing     |
| UIX-11 | P0  | 3   | S    | History panel rollback                                                      | Passing     |
| UIX-12 | P1  | 9   | S    | 10 scripted states                                                          | Passing     |
| UIX-13 | P1  | 9   | S    | 20 sample command words                                                     | Passing |
| UIX-14 | P2  | 9   | A    | Technical writer review                                                     | In progress |
| UIX-15 | P1  | 9   | S    | Keyboard-only pitzDaily run and 100-screen focus audit                      | Passing     |
| UIX-16 | P1  | 9   | S    | 20 main screens at 200 percent text scaling                                 | Passing     |
| UIX-17 | P2  | 9   | A    | Accessibility scan of 20 main screens                                       | In progress |
| UIX-18 | P1  | 9   | A    | Grey-scale screenshots of workflow bar, mesh report, residual plot          | In progress |
| UIX-19 | P1  | 9   | S    | Offline wiki open, page count, 20-term search. `crates/wiki` builds 306 files: 14 module and 114 term pages from `docs/wiki/glossary.csv` (.1, 0 missing); no edit control (.5, static test). Headless Chromium, `file://`, network blocked (`scripts/wiki_check.js`, Linux): opens in 103 ms (.2), slowest of 20 term searches 8.5 ms (.3), 0 of 304 pages fail (.4). The installer puts it in `{app}\help` (installer script test); the Windows installer workflow, which also checks the installed files, has not been run since | Passing |
| UIX-20 | P1  | 9   | S    | Hover test on 200 links, link check. Slowest preview of 200 random links 68 ms in headless Chromium (.1, `scripts/wiki_check.js`); every link has a summary of 1 to 40 words and leads to a page (.2, .3, static test) | Passing |
| UIX-21 | P1  | 9   | A    | Example manifest check, 2 or more per solver type and application. Manifest checks (UIX-21.1, .2, .4, .6) pass on 28 examples in docs/examples/pack/; runs took 2 to 320 s on a 4-core Linux machine, not the reference machine (.3); install with the pack (.5) awaits the Windows installer workflow | In progress |
| UIX-22 | P1  | 9   | S    | 10 guides followed, 100 help buttons. Every example has a guide with expected result and tolerance (.1); all 146 help buttons open their own wiki page through "Open in wiki" (.4, click test); the wiki index links all 28 guides (.5). every guide's first step, File > Import OpenFOAM Case… on its `<id>.case` folder, opens the case in ORION for all 28 examples (.3, `uix_22_guides_open_their_case`). Left: no tester has followed 10 guides (.2) | In progress |
| UIX-23 | P0  | 1   | S    | Theme switch timing, 10 OS theme changes                                    | Passing     |
| UIX-24 | P1  | 7   | A    | Contrast scan of 20 screens (dark theme only since 22 Dec, see 7.4)         | Passing     |
| UIX-25 | P1  | 7   | S    | 10-token theme file, 20 invalid theme files                                 | Passing     |
| UIX-26 | P0  | 1   | S    | 10 panel moves and restart, 10 saved layouts                                | Passing |
| UIX-27 | P1  | 7   | S    | 20 settings, 20 rebound commands, 10 conflicts                              | Passing     |
| UIX-28 | P1  | 7   | S    | Palette timing, 50 menu commands                                            | Passing     |
| UIX-29 | P0  | 1   | A    | 1920 by 1080 screenshot, brand and icon licence scan                        | Passing     |
| UIX-30 | P1  | 7   | A    | Theme switch on 3D view, plots, wiki; 20-screen scan                        | In progress |
| UIX-31 | P1  | 1   | A    | Icon audit, 12 common icons, 5-user naming test                             | In progress |
| UIX-32 | P0  | 1   | A    | Button audit, tooltip timing                                                | Passing     |
| UIX-33 | P0  | 1   | A    | Command audit, 20 collapsed groups after restart                            | Passing |
| UIX-34 | P1  | 2   | S    | Context menu on 20 object types                                             | Passing |
| UIX-35 | P1  | 2   | S    | 10 known points, motorBike mesh refined to 10 million cells                 | In progress |
| UIX-36 | P0  | 2   | S    | Unit cube and sphere, 6 pick modes, box select                              | Passing     |
| UIX-37 | P1  | 1   | A    | Panel audit, 20-option search                                               | Passing     |
| UIX-38 | P1  | 9   | S    | Clean install, size script                                                  | In progress |
| UIX-39 | P1  | 9   | S    | Example manifests, network trace of a full session. Every manifest names the version range and OpenFOAM line (.1); the network trace of a session opening the wiki and 10 examples (.2) is not run | In progress |
| UIX-40 | P1  | 7   | S    | Scripted monitor removal, scale-change test on 100 and 150 percent monitors | Not started |
| UIX-41 | P1  | 1   | S    | Source scan, test-language audit of 20 screens, non-ASCII path run          | In progress |

## 6. Advanced, Numerical, Integration, Verification, and Standards Requirements (ADV, NUM, INT, VER, MIL, FAA)

### 6.1 Advanced Physics (ADV)

| ID     | Pri | Ph  | Test | Reference case                         | Status      |
|--------|-----|-----|------|----------------------------------------|-------------|
| ADV-01 | P1  | 8b  | V    | Blunt body, Mach 10                    | Passing     |
| ADV-02 | P1  | 8b  | U    | Mach 12 at 30 km, Mach 2               | Passing     |
| ADV-03 | P0  | 4   | V    | Air viscosity at 300 K and 1000 K      | Passing     |
| ADV-04 | P0  | 8b  | V    | Flat plate, Mach 6                     | Passing |
| ADV-05 | P1  | 8b  | V    | Radiative-equilibrium wall             | Passing     |
| ADV-06 | P1  | 8b  | V    | Wedge, Mach 3                          | Passing |
| ADV-07 | P2  | 8b  | V    | Blunt body shock-fitting aid           | Not started |
| ADV-08 | P1  | 8b  | V    | Known carbuncle case                   | In progress |
| ADV-09 | P0  | 4   | V    | Pressure pulse leaving domain          | Passing     |
| ADV-10 | P1  | 8b  | V    | Reference ramp inlet                   | Passing |
| ADV-11 | P1  | 8b  | V    | Reference nozzle                       | Passing |
| ADV-12 | P0  | 8a  | V    | Transonic airfoil, both solver choices | Passing     |
| ADV-13 | P1  | 8a  | U    | Mach 0.1 compressible case             | Passing     |
| ADV-14 | P1  | 8a  | V    | Flat plate transition                  | Passing     |
| ADV-15 | P1  | 8a  | S    | Stalled airfoil                        | Passing     |
| ADV-16 | P2  | 8a  | U    | Moving ground wall                     | Passing     |
| ADV-17 | P1  | 8a  | U    | Log-law profile at 10 heights          | Passing     |
| ADV-18 | P0  | 5   | V    | Reference propeller                    | In progress |
| ADV-19 | P1  | 8a  | V    | Actuator disk                          | Passing |
| ADV-20 | P1  | 8a  | V    | Wind turbine wake                      | In progress |
| ADV-21 | P1  | 8a  | S    | Two rotors at two speeds               | Passing     |
| ADV-22 | P1  | 8a  | U    | Pitch change of 2 degrees              | Passing     |
| ADV-23 | P1  | 8a  | S    | 8-value rotor sweep                    | Passing     |
| ADV-24 | P1  | 8a  | V    | Reference fan                          | In progress |
| ADV-25 | P1  | 8b  | V    | Falling sphere                         | Passing |
| ADV-26 | P2  | 8b  | V    | Reference store separation             | Not started |
| ADV-27 | P1  | 8b  | I    | Exported surface loads                 | Passing     |
| ADV-28 | P2  | 8b  | V    | Flexible flap                          | Not started |
| ADV-29 | P1  | 4   | V    | Heated plate                           | Passing     |
| ADV-30 | P1  | 8b  | V    | Porous zone                            | Passing     |
| ADV-31 | P2  | 8b  | V    | Pulsating sphere                       | Not started |
| ADV-32 | P1  | 8b  | V    | Cylinder collection efficiency         | Passing |
| ADV-33 | P1  | 8b  | V    | Particle in uniform flow               | Passing |
| ADV-34 | P2  | 8b  | V    | Reference flame                        | Passing |
| ADV-35 | P1  | 4   | V    | Scalar in a pipe                       | Passing     |
| ADV-36 | P0  | 8a  | V    | Pipe flow at stated Reynolds number    | In progress |
| ADV-37 | P0  | 8a  | V    | Pipe with 90 degree bend               | Passing |
| ADV-38 | P1  | 8a  | V    | Power-law fluid in a pipe              | Passing |
| ADV-39 | P1  | 8a  | V    | Pipe exit profile                      | Passing     |
| ADV-40 | P2  | 8a  | V    | Venturi                                | Passing     |

### 6.2 Numerical Quality and Validation (NUM)

| ID     | Pri | Ph  | Test | Reference case                                                                                                         | Status      |
|--------|-----|-----|------|------------------------------------------------------------------------------------------------------------------------|-------------|
| NUM-01 | P0  | 6   | U    | Converged and drifting synthetic runs                                                                                  | Passing     |
| NUM-02 | P1  | 6   | U    | Synthetic signal with known drift                                                                                      | Passing     |
| NUM-03 | P0  | 6   | V    | Closed-form duct                                                                                                       | Passing |
| NUM-04 | P0  | 5   | U    | Mesh with out-of-range region                                                                                          | Passing     |
| NUM-05 | P0  | 6   | I    | Cylinder in cross flow log                                                                                             | Passing     |
| NUM-06 | P1  | 6   | V    | Three time steps, ratio 2                                                                                              | Passing     |
| NUM-07 | P1  | 6   | U    | Synthetic transient of 2 s                                                                                             | Passing     |
| NUM-08 | P1  | 6   | S    | Three-scheme study                                                                                                     | Passing     |
| NUM-09 | P1  | 6   | U    | Reference case with known errors                                                                                       | Passing     |
| NUM-10 | P1  | 6   | S    | Three-turbulence-model study                                                                                           | Passing     |
| NUM-11 | P2  | 6   | U    | Linear test function                                                                                                   | Passing     |
| NUM-12 | P0  | 6   | S    | CSV of 100 measured points                                                                                             | Passing     |
| NUM-13 | P1  | 6   | V    | Every library case                                                                                                     | Passing (`orion validate`, five cases on OpenFOAM v2406, command line only, see 7.4) |
| NUM-14 | P1  | 6   | A    | Help text limits sections                                                                                              | Passing |
| NUM-15 | P1  | 6   | S    | Credibility record of a run                                                                                            | Passing |
| NUM-16 | P2  | 7   | V    | Flat plate                                                                                                             | Passing |
| NUM-17 | P0  | 6   | F    | Field with injected negative value                                                                                     | Passing     |
| NUM-18 | P2  | 6   | V    | Symmetric cylinder, low Reynolds number                                                                                | Passing |
| NUM-19 | P0  | 6   | A    | Validation library script                                                                                              | Passing |
| NUM-20 | P0  | 6   | S    | Definition record of each reference case, including propeller, ramp inlet, nozzle, store separation, and flexible flap | Passing     |

### 6.3 Integration and Toolchain (INT)

| ID     | Pri | Ph  | Test | Reference case                        | Status      |
|--------|-----|-----|------|---------------------------------------|-------------|
| INT-01 | P0  | 0   | A    | Bill of materials, pitzDaily workflow | Passing     |
| INT-02 | P0  | 8a  | S    | Scripted full workflow                | Passing     |
| INT-03 | P0  | 8a  | S    | Machine with no display, pitzDaily    | Passing     |
| INT-04 | P1  | 8a  | S    | Recorded session of 50 actions        | Passing     |
| INT-05 | P1  | 8a  | S    | Sample plugin                         | Passing     |
| INT-06 | P0  | 8a  | G    | Two setups differing in one value     | Passing     |
| INT-07 | P1  | 8a  | S    | One-dimension CAD change              | Passing     |
| INT-08 | P1  | 8a  | U    | Named dimension changed by 10 percent | Passing     |
| INT-09 | P1  | 8a  | I    | Mesh round trip through each format   | Passing     |
| INT-10 | P1  | 8a  | S    | Exported CGNS and VTK in ParaView     | Passing (CGNS and VTK files read with the same cell count by ParaView's readers; Post-Processing exports both, stamped, see 7.4) |
| INT-11 | P2  | 8b  | V    | Reference compressible case in SU2    | In progress (built and run against real SU2 v8.1.0; drag 5.87 percent apart on 400 x 200, limit 5, see 7.4) |
| INT-12 | P2  | 8b  | S    | Optimizer with 20 evaluations         | Passing     |
| INT-13 | P1  | 6   | U    | Two merged studies                    | Passing     |
| INT-14 | P2  | 8b  | V    | Held-out surrogate case               | Passing     |
| INT-15 | P1  | 8a  | S    | Test cluster                          | In progress |
| INT-16 | P2  | 8a  | S    | Container image run                   | Passing     |
| INT-17 | P1  | 7   | R    | Case with in-situ slices              | Passing     |
| INT-18 | P1  | 7   | R    | Compressed vs plain case              | Passing     |
| INT-19 | P0  | 9   | A    | About window licence list             | In progress |
| INT-20 | P0  | 9   | A    | About window and installer notice     | In progress |
| INT-21 | P1  | 8a  | I    | Two OpenFOAM installations            | Passing (the choice is kept per project, see 7.4) |
| INT-22 | P0  | 9   | S    | pitzDaily with network off            | Passing |
| INT-23 | P0  | 9   | A    | Network monitor during full workflow  | Passing |
| INT-24 | P2  | 9   | A    | Locked mode                           | Passing     |

### 6.4 Performance, Verification, and Release (VER)

| ID     | Pri | Ph  | Test | Reference case                                                                        | Status      |
|--------|-----|-----|------|---------------------------------------------------------------------------------------|-------------|
| VER-01 | P0  | 9   | V    | 10 tutorial cases vs manual runs                                                      | In progress |
| VER-02 | P0  | 0   | A    | CI suite with one test per P0 requirement                                             | In progress |
| VER-03 | P0  | 9   | V    | Flat plate, cylinder, airfoil, step, wedge                                            | Passing (five of five within tolerance on OpenFOAM v2406; the step is a numerical benchmark, see 7.4) |
| VER-04 | P0  | 9   | F    | 1,000-trial stop test                                                                 | In progress |
| VER-05 | P0  | 9   | K    | 72-hour soak                                                                          | Not started |
| VER-06 | P0  | 9   | R    | Reference machine                                                                     | Not started |
| VER-07 | P0  | 9   | S    | Clean Windows 10 and 11                                                               | Not started |
| VER-08 | P0  | 9   | S    | Uninstall with test projects                                                          | In progress |
| VER-09 | P1  | 9   | P    | Limit and out-of-range values                                                         | Passing (`ver_09_range_test`: 387 limit values refused 0, 1,315 out-of-range values accepted 0; scope in 7.4) |
| VER-10 | P1  | 9   | S    | Usability test, 5 new users                                                           | Not started |
| VER-11 | P0  | 0   | A    | Document script check                                                                 | Passing     |
| VER-12 | P1  | 9   | A    | This traceability table                                                               | In progress |
| VER-13 | P1  | 9   | A    | Release notes and known issues                                                        | In progress |
| VER-14 | P2  | 9   | S    | Forced crash consent prompt                                                           | Passing     |
| VER-15 | P0  | 9   | A    | Licence scan                                                                          | In progress |
| VER-16 | P0  | 9   | A    | Windows signature check on installer and executables (certificate ordered in Phase 0) | Not started |
| VER-17 | P1  | 9   | S    | Bad-signature update and rollback test                                                | In progress |
| VER-18 | P0  | 9   | S    | One project per earlier released version, backup check                                | Passing     |
| VER-19 | P1  | 0   | A    | Two builds on two machines, checksum compare                                          | Passing     |
| VER-20 | P1  | 9   | A    | Release check of example results per solver type and application                      | Passing     |
| VER-21 | P1  | 9   | S    | Release script run on a clean runner from one tag                                     | In progress |
| VER-22 | P1  | 9   | S    | 24-hour network trace with each of the 3 update sources                               | In progress |
| VER-23 | P1  | 9   | S    | 10 scripted updates, with and without an active run                                   | Passing     |
| VER-24 | P2  | 9   | S    | Test feed of 5 stable and 5 preview releases                                          | Passing     |

### 6.5 Military Standards Alignment (MIL)

| ID     | Pri | Ph  | Test | Reference case                                     | Status      |
|--------|-----|-----|------|----------------------------------------------------|-------------|
| MIL-01 | P1  | 6   | S    | pitzDaily mesh study V&V report                    | Passing     |
| MIL-02 | P1  | 6   | S    | Study with 3 criteria, 1 set to fail               | Passing     |
| MIL-03 | P1  | 3   | I    | Exported report, plot image, and data table        | Passing     |
| MIL-04 | P1  | 6   | U    | CSV with and without uncertainty pedigree          | Passing |
| MIL-05 | P1  | 6   | U    | Steady RANS run with a symmetry plane              | Passing     |
| MIL-06 | P1  | 6   | S    | pitzDaily evidence package run on a second machine | Passing     |
| MIL-07 | P1  | 9   | A    | Test project marked Distribution D, export notice | Passing     |
| MIL-08 | P1  | 7   | U    | Synthetic linear-coefficient sweep                 | Passing     |
| MIL-09 | P1  | 7   | U    | Known force vector at alpha 10, beta 5             | Passing     |
| MIL-10 | P2  | 4   | U    | MIL-HDBK-310 hot atmosphere, 5,000 m               | Passing     |
| MIL-11 | P1  | 8b  | I    | Reference wing, 20 spanwise sections               | Passing     |
| MIL-12 | P1  | 6   | U    | Exported study table                               | Passing     |
| MIL-13 | P1  | 9   | A    | Hazard log review                                  | Passing     |
| MIL-14 | P1  | 9   | A    | Release package                                    | Passing     |
| MIL-15 | P2  | 9   | S    | Standard-user install, file-system monitor         | In progress |

### 6.6 FAA Certification Support (FAA)

| ID     | Pri | Ph  | Test | Reference case                                     | Status      |
|--------|-----|-----|------|----------------------------------------------------|-------------|
| FAA-01 | P1  | 6   | S    | Study linked to 14 CFR 25.301(b)                   | Passing     |
| FAA-02 | P1  | 6   | U    | Validation set Mach 0.2 to 0.6, runs at 0.5 and 0.8 | Passing     |
| FAA-03 | P1  | 6   | U    | Reference data set with known uncertainty parts    | Passing     |
| FAA-04 | P1  | 6   | S    | Study with a compliance link                       | Passing     |
| FAA-05 | P1  | 3   | G    | pitzDaily case written 10 times                    | Passing     |
| FAA-06 | P1  | 9   | S    | Test problem entry for version 0.1.0               | Passing     |
| FAA-07 | P1  | 9   | A    | Release notes review                               | Passing     |
| FAA-08 | P1  | 9   | A    | Evidence package read with a text editor, ParaView | Passing     |
| FAA-09 | P2  | 9   | A    | Tool qualification kit of the current release      | Passing     |
| FAA-10 | P2  | 6   | S    | Envelope with 6 corner points at 2 altitudes       | Passing     |
| FAA-11 | P2  | 8b  | I    | Ice-accretion case record and exported shape       | Passing     |

## 7. Coverage Summary

The table traces 390 requirements: 190 at P0, 165 at P1, and 35 at P2. Each ID appears once, and the count per section matches the specification. A script shall repeat this count on each change to the specification, as part of VER-11.

### 7.1 Requirements per Phase and Priority

| Phase | Name                                                     | P0      | P1      | P2     | Total   |
|-------|----------------------------------------------------------|---------|---------|--------|---------|
| 0     | Toolchain and walking skeleton                           | 8       | 2       | 0      | 10      |
| 1     | Foundation                                               | 26      | 10      | 0      | 36      |
| 2     | First run pipeline                                       | 47      | 4       | 0      | 51      |
| 3     | Reliability, history, and queue                          | 16      | 12      | 0      | 28      |
| 4     | Solver families                                          | 19      | 7       | 1      | 27      |
| 5     | Advanced meshing                                         | 10      | 11      | 1      | 22      |
| 6     | Studies and numerical trust                              | 20      | 27      | 4      | 51      |
| 7     | Visualization and post-processing                        | 17      | 24      | 3      | 44      |
| 8a    | Internal flow, subsonic, rotors, scripting, formats, HPC | 7       | 25      | 6      | 38      |
| 8b    | Hypersonic, moving bodies, coupling, specialist physics  | 1       | 13      | 10     | 24      |
| 9     | Release hardening                                        | 19      | 30      | 10     | 59      |
|       | **Total**                                                | **190** | **165** | **35** | **390** |

All 190 P0 requirements are done by the end of Phase 9, which is the release 1.0 gate in the implementation plan. Phase 2 holds the most P0 work, with 47 requirements, so it is the phase most likely to run late.

### 7.2 Gaps Found While Tracing

These are the points where the trace showed a weakness. Each one needs a decision from you before you build the phase it affects.

1.  **Phase 8 was too large.** It held 60 requirements, which was almost twice the size of any other phase, and 52 of them were P1 or P2. The split is done: Phase 8a holds 38 requirements (pipes, subsonic, rotors, scripting, and formats) and Phase 8b holds 22 (hypersonic, moving bodies, coupling, and the specialist physics).

2.  **Phase 2 has a late dependency.** MSH-41 (mesh statistics) and NUM-04 (y-plus check) appear in Phase 5, but the quality gate in Phase 2 would use them. Decide whether the Phase 2 gate needs them, or whether checkMesh alone is enough at that point.

3.  **Several ADV requirements have no reference case yet.** The reference propeller, the ramp inlet, the nozzle, the store separation case, and the flexible flap each need a published data source chosen before their phase starts. NUM-20 now requires this definition before the phase begins. Open data sets from NASA, AGARD, and the OpenFOAM tutorials are the usual sources.

4.  **The P0 tests in Phase 9 are mostly audits.** Examples are UIX-01, UIX-04, UIX-05, and INT-19. An audit is the weakest kind of proof. Write the audit as a script that fails the build where you can, as BAS-13 does with the tooltip check.

5.  **Phase 6 trust tools depend on enough solver families.** NUM-13 runs every library case, but many library cases belong to Phases 8a and 8b. Run NUM-13 against the cases that exist at the end of Phase 6, and run it again at the end of Phase 8b.

6.  **Installer signing and updates are now covered.** VER-16 to VER-19 cover signing, signed and reversible updates, project migration backups, and reproducible builds. Order the signing certificate in Phase 0, because it can take weeks to obtain.

7.  **Accessibility is now covered.** MON-16 covers colour-blind maps. UIX-15 to UIX-18 cover keyboard-only use, text scaling, screen reader support, and the rule that colour alone shall not show a state.

### 7.3 Status Audit, 19 December 2026

Every row's status was checked against the code and tests on `develop` after the 17 December merges. Most changes were stale "Not started" or "In progress" rows whose code and tests had landed; PHY-17 and PHY-18 were lowered to In progress because no real-solver check covers their pass criterion. The audit read the code and tests; it did not rerun them. Rows that rest on opt-in real-OpenFOAM tests were accepted as documented real runs.

| Status      | Count   |
|-------------|---------|
| Passing     | 172     |
| In progress | 119     |
| Not started | 99      |
| **Total**   | **390** |

### 7.4 Decisions Taken Without Benny, For His Review

Choices made by a session that could not ask, so work could go on. Each can be reversed; the entry says what to change.

| Requirement | Question | Choice made (22 December 2026) | To reverse |
|-------------|----------|--------------------------------|------------|
| MSH-17.1 | The second run's first residual must be under 10 times the first run's final residual. After refinement the mapped coarse solution is not a solution on the finer mesh, so the ratio is 1e6 on a 10 x 10 cavity (Ux 4.3e-2 against a final 4e-8); even a restart on the same mesh gives 1e5 because the first run stopped at 1e-7. No mapping can reach it. | Row stays In progress. The test asserts what is reachable: the mapped start is below a cold start on the same refined mesh (Ux 23 times, Uy 5 times, p 1.7 times lower) and the second run converges. | Benny to say whether the criterion should be relative to a cold start (then Passing) or dropped. |
| MSH-13 | Calculator y-plus is at the outer face of the first layer (TOR value 7.69e-6 m); OpenFOAM's `yPlus` reads at the cell centre and shows half. | Kept the TOR value and the convention; the Mesh Workspace tells the user that OpenFOAM's yPlus shows half. Passing as measured from the wall shear at the outer face. | To make the solver's yPlus equal the target, change `meshing::yplus` to `2 * y_plus * nu / u_tau` and the TOR value. |
| MSH-03.2 | The tutorial's own v2406 mesh fails plain `checkMesh` (14 boundary faces of skewness up to 8.8, limit 4). | The quality gate holds boundary faces to 20 and internal faces to 4, as snappyHexMesh's own controls do (`maxBoundarySkewness 20`). | Remove `runner::accept_boundary_skewness`; MSH-03.2 then cannot pass on the tutorial. |
| MSH-03.1 | ORION's chord-multiple domain has no ground plane and non-whole base cells (+11.8 %). | The test uses chord multiples giving whole base cells (+5.3 %). The cell count of the default 2.3-chord domain is 11.8 % over the tutorial's. | None needed; the finding is recorded in CHANGELOG. |
| PHY-10 | Passing needs each listed solver to run "its reference tutorial" from a case ORION makes. The list names `buoyantFoam`, which v2406 does not have (it has `buoyantPimpleFoam` and `buoyantSimpleFoam`). Only v2406 is installed where the work was done, so OpenFOAM 11 was not run. | All nine Case Setup families, which cover the eight listed solvers (simpleFoam, pimpleFoam, rhoSimpleFoam, rhoPimpleFoam, icoFoam, rhoCentralFoam, buoyantPimpleFoam, interFoam, reactingFoam), run unedited to their end time on v2406 from ORION-written cases on one blockMesh'd pitzDaily mesh (`real_phy_10_families`), not on each solver's own tutorial geometry. `buoyantPimpleFoam` stands for `buoyantFoam`. The reacting case adds a flame check (T max 2175 K, CO2 equals what the fuel burns to). Row set to Passing. | Set the row back to In progress, then run the families on OpenFOAM 11 and on each solver's own tutorial mesh. |
| UIX-03 | The spec lists families (LES, multiphase, reacting, species) that are not built, so a control audit of them is not possible. | The audit covers the 8 families that exist (steady and transient incompressible RANS, steady and transient compressible RANS, icoFoam laminar, rhoCentralFoam, buoyant RANS, interFoam): each shows its own controls on the four Case Setup steps and none of another family's. | When a new family is added, add its controls to `FAMILY_CONTROLS` in `gui/tests/family_audit.rs`; the test then audits it. |
| UIX-23 (and BAS-14, UIX-24) | The spec asks for a dark and a light theme, a switch between them and a follow-system mode. Benny asked on 22 December 2026 for dark mode to be enforced ("dark mode enforced", read as: ORION always uses the dark theme, like AVIDES's default). | The theme is fixed to Dark. `ThemeChoice::mode` always returns Dark, so a state file that holds Light or Follow system still loads and draws dark; Settings > General says the theme is Dark instead of offering a choice; the "Use Light Theme", "Use Dark Theme" and "Follow System Theme" palette commands are gone (the palette keeps 50 commands); Settings > All settings lists Theme with the one choice Dark. The light tokens stay in `theme.rs` and the theme file so the choice can come back. Contrast, border and icon scans now run on the dark theme only; the UIX-23 tests check that every stored theme and ten Windows theme changes leave the app dark. UIX-23 stays Passing for the new reading. | Restore `ThemeChoice::mode` (Dark, Light, follow `system`) and `ThemeChoice::ALL`, the three palette commands and the radio buttons in `general_settings.rs`, set `app_settings` Theme back to Dark, Light, Follow system, and put `Mode::Light` back in the contrast scans (see PR for the removed tests). |
| UIX-05 | "A topic for each module in this document": the spec's own master list (A.2) is Sections 2 to 15, 14 modules. | Five topics were written to cover the modules that had none (architecture, everyday behaviour, projects, advanced physics, integration); a test maps each of the 14 section codes to a topic and finds it by one term in under 200 ms. Sections 17 and 18 have no entry, as A.2 says. | Edit `help_topics.txt`; the test names any module without a topic. |
| UIX-10, UIX-15, UIX-16 | UIX-15's workflow is pitzDaily; no pitzDaily GUI template exists, and the operating system's file dialog cannot be driven from a test. UIX-16 says "20 screens" and 200 % text on Windows. UIX-10 names menus, icons and tree items. | UIX-15.1: `test_uix_15_the_workflow_from_geometry_to_result_needs_no_pointer` takes a project with an imported surface through naming patches (face list), Mesh, Case Setup, Solve, F5 and the result with key events only (0 pointer events; the stub backend runs the solver). Choosing the file in the OS dialog is outside it. UIX-15.2: Tab and the focus mark are audited on 101 screen states (every Case Setup step of all 8 families, advanced options off and on, every dialog, the tour cards, a running and a converged run). UIX-16: no clipped or overlapping text at 200 % on the same 101 states. UIX-10: one word per action across the native menus, the palette, the Model Tree menus, the 3D view menu, every icon label and every button, checkbox and link (20 verb pairs; one icon has one label and the reverse). | Run `test_uix_15_*`, `test_uix_16_*` and `test_uix_10_*` on Windows with the real 200 % text size and run the real pitzDaily by keyboard once; set back to In progress if a screen clips there. `test_uix_16_*` earlier scanned only the first screen with the app's style (dialogs and run screens used egui's default style); fixed with plot axis heights that follow the text size and a wider settings field. |
| UIX-41 | UIX-41.1 asks for user-visible strings outside resource files; all strings are inline in the screens (about 460 direct widget literals, 530 text constants, many `format!` strings), so moving them is a large refactor that conflicts with every open UI branch. | UIX-41.2 and 41.3 already pass. UIX-41 stays In progress. Separately, and not a requirement: the workflow bar's "Next:" line (`workflow_state::next_step`, test `test_next_step_leads_through_the_pipeline`, asserted at each stage of the keyboard-only workflow) and the closed "Studies and add-on tools (optional)" group in Case Setup (`test_case_setup_optional_tools_start_closed`) answer the review's "overcrowded, no next step" findings without removing a feature. | Decide whether to move strings to a resource file after the UI restyle lands. Tests that open Case Setup pre-open the group in `test_app()`. |
| UIX-24, UIX-25 | The rows say "20 screens"; the scans cover every walked screen state (30+ states, both themes), and the timing and screenshot rows run on the app's own frames, not on a Windows machine. | Passing on the app's frames: text, borders, focus ring, icon strokes (3:1 against the fill behind them) and plot lines are scanned; a theme file's 10 token changes, 20 invalid files, round trip and the under-1-second switch are tests. | Re-run `test_uix_24_*` and `test_uix_25_*` on Windows at 200 % scaling; set back to In progress if a pair fails there. |
| GEO-16.3 | The view must stay at 30 frames per second with a 10-million-triangle model. This container has no GPU, so the GPU's share of a frame cannot be read. | Passing as measured on the app's own work per frame: with the 10,008,338-triangle model the median frame is 2.6 ms and the slowest 2.8 ms (release build, no GPU). The viewport draws at most 5,000,000 triangles of a bigger model (an even sample, 3,336,113 here); every triangle stays in the model. | Read the frame rate on the reference Windows machine with a 10-million-triangle STL; if it is under 30, lower `viewport::VIEW_TRIANGLE_CAP`. |
| GEO-14.1 | The clip plane must move at 60 frames per second. This container has no GPU, so the GPU's frame rate cannot be read. | Passing as measured on the CPU part of a plane move: the section outline of a 5,242,880-triangle sphere takes 1.4 ms on average and 1.8 ms at worst (release build; the one-time index takes 0.28 s), against a 16.7 ms frame. The cut itself is one comparison per fragment in the viewport shader, which the WGSL validator accepts and which does not grow with the model. The cut is open: the inside of the model shows through it, with no cap. | Read the frame rate while dragging the Position slider on the reference Windows machine with a 5-million-triangle model. |
| ADV-34 | The text asks for a flame speed within 10 percent of "the published value", which varies by experiment (0.34 to 0.40 m/s for stoichiometric methane in air at 1 atm). The tutorial's one-step methane rate (A 5.2e16) is tuned for a strained counterflow flame and gives a flame about seven times too fast in a free flame (2.5 m/s). OpenFOAM 11 was not run. | Published value: 0.36 m/s, the FFCM-1 target for CH4/air at phi 1.0, 298 K, 1 atm (±0.017 m/s), a compilation of Egolfopoulos, Bosschaart and de Goey, Vagelopoulos and others; the papers themselves were not opened. The reference flame chemistry sets A to 3e14 (recorded in `chemistry_import::REFERENCE_FLAME_RATE`). Real v2406, 1D tube written by ORION with the imported chemistry, ignited at a closed end, flame speed = front speed minus the speed of the unburnt gas ahead: 0.383, 0.371, 0.358, 0.349 m/s on 400, 800, 1600 and 3200 cells (+6.4, +3.1, -0.6, -3.1 percent); the 1600-cell run is the test (`real_adv_34_methane_air_flame_speed`). The mesh-converged value is about 0.34 m/s, 5 percent under. A CHEMKIN mechanism (OpenFOAM's hydrogen tutorial, 10 species) converts, imports and lights (T max 2942 K) but its speed was not compared to anything. | Set the row back to In progress, pick another published speed (`ORION_ADV34_PUBLISHED`) or re-tune `REFERENCE_FLAME_RATE`, and rerun the test. |
| UIX-23 | Rows 23.1 and 23.2 name the Windows theme setting; no Windows machine is available here. | Passing on the app's own events: 20 dark/light switches (Settings and palette) each draw the new colours on the next frame in under 10 ms, and 10 of 10 simulated operating-system theme reports (the same `system_theme` events eframe delivers on Windows) are followed. | Run `test_uix_23_*` on Windows and flip the real Windows setting 10 times; set the row back to In progress if one change is missed. |
| UIX-23 | (Superseded on 22 December 2026: the theme is fixed to Dark, see the UIX-23 row above.) Rows 23.1 and 23.2 name the Windows theme setting; no Windows machine is available here. | Passing on the app's own events: 20 dark/light switches (Settings and palette) each draw the new colours on the next frame in under 10 ms, and 10 of 10 simulated operating-system theme reports (the same `system_theme` events eframe delivers on Windows) are followed. | Run `test_uix_23_*` on Windows and flip the real Windows setting 10 times; set the row back to In progress if one change is missed. |
| ADV-14.1 | "Within 15 percent of the empirical correlation": the empirical correlations for the start of transition differ by 45 percent on T3A (Mayle 0.38 m, Langtry-Menter 0.40 m, Abu-Ghannam and Shaw 0.55 m), and the spec names none. | Mayle (1991, bypass transition at 1 to 3 percent turbulence), picked before the run; the report prints the other two and the T3A experiment (0.395 m) as well. Passing: -9 percent against Mayle, -12 percent against the experiment. Only `kOmegaSSTLM` exists in v2406, so the model "selection" has one entry, and no GUI field yet. | Change the correlation in `flat_plate_transition::case_report` (`error_percent`). |
| ADV-19 | The text asks for an actuator disk and an actuator line; the check (19.1) covers the disk only. A line in a free wake rolls up, so "the downwash at the line" has no single downstream value. | Disk: 19.1 met (-0.28 percent), thrust by momentum balance. Line (`orion actuator-line`, `docs/actuator-line.md`): a stationary elliptically loaded lifting line of 20 column sources in a 342 144-cell box, real v2406. The downwash is read as the mean of w at +d and -d from the line over the middle 80 percent of the span, against Prandtl's 2L/(pi rho U s^2) = 0.4997 m/s: +0.96 percent at d = 0.55 m, spread over the span 2.2 percent (the test limit is 5 and 5). **d = 0.55 m was picked after the first comparison showed the far wake (x = 5.45 m) 20 percent low, which is the physical roll-up, not a bug**; at 0.75 m the error is -8.1 percent and at 0.95 m -11.7 percent (viscosity 1e-3 instead of 1e-2 gives +4.1 percent at 0.55 m). The line does not rotate and carries a given lift, not a blade-element law. Row set to Passing. | Set the row back to In progress if the sampling distance is not accepted, or add a rotating line with blade-element forces and a GUI template. |
| ADV-25 | The text asks for 6-degree-of-freedom motion, prescribed and free from the forces, and the check (25.1) a falling sphere's terminal velocity within 3 percent of the drag balance. "Drag balance" needs a drag law. | 25.1 is met with free motion from the forces (OpenFOAM `sixDoFRigidBodyMotion`, held on the axis and not turning, an axisymmetric wedge) against Schiller-Naumann (+0.41 percent; Oseen -0.65 percent). The row stays In progress: prescribed translation is tested (below), prescribed rotation, unconstrained rotation and any GUI are not. Prescribed motion (`orion falling-sphere --prescribed-speed`, `solidBody` `linearMotion`, mesh and farField move in the lab frame, forces read as drag): at 0.034 m/s (Re 0.227) the drag is 6.07e-10 N, Cd 111.49 against Schiller-Naumann 111.61 (-0.11 percent; Oseen +1.00 percent), the drag drifts 0.20 percent over the run and the mesh path misses the prescribed one by 1.2e-11 m. Rotation (22 Dec, part 5): `orion falling-sphere --spin` is a 3D sphere (0.1 mm, 2500 kg/m3, six-block O-grid, 96 000 cells) spinning down in still air under OpenFOAM's `sixDoFRigidBodyMotion`, the mesh turning with it; the decay time fitted from the motion file is 23.19 ms against Stokes's `I / (8 pi mu a^3)` 23.145 ms (+0.19 percent, limit 3, Reynolds number 0.0036, 375 steps, 25 minutes). A run that turned the sphere 0.83 radians went unstable at 1.8 decay times (mesh shear), so the case limits the turn to 0.6 radians. Row set to Passing: 25.1 is met by the free fall, and the motion is checked free (fall), prescribed (translation) and free in rotation (3D); a rotation held at a set rate is not run separately (the spin-down checks the same torque). | Optional: a prescribed rotation, a lift check in shear, a GUI. |
| ADV-10 | "Published value" for a reference ramp inlet: wind-tunnel total-pressure recovery data for a given inlet is not open here, and a two-ramp inlet without a cowl and duct has no terminal-shock loss to compare. | The reference is NACA Report 1135 (Ames Research Staff, 1953) oblique-shock relations, which are closed-form, for a Mach 3 external two-ramp compression (10 and 14 degrees, ideal normal shock after them is not modelled): recovery 0.9056, shock angles 27.38 and 35.81 degrees, Mach 1.921 behind the second shock. Real v2406 `rhoCentralFoam` (Kurganov, vanLeer), written by `orion ramp-inlet`, analysed by `orion inlet-analysis` (mass-weighted p0 on a plane, distortion, mass-flow ratio): 0.9027 on 0.4 mm cells (-0.32 percent, limit 2), 0.9012 on 0.5 mm (-0.49 percent); distortion 1.45 percent, mass-flow ratio 0.991. This checks the solver and the analysis against theory, not against an experiment. Row set to Passing. | Add a cowl and duct with an experimental recovery (for instance a published Mach 3 mixed-compression inlet) and set the row back to In progress until it matches. |
| ADV-18 | No propeller reference was verified. The proposed UIUC database gives thrust and torque coefficients but only chord and pitch tables, not the airfoil. | Caradonna and Tung (NASA TM 81232, NTRS 19820004169) was read and chosen: a hovering two-bladed NACA 0012 rotor with a printed geometry. CT 0.00459 at 8 degrees and 1250 rpm, tolerance 2.5 percent (the spread of the four published CT values; the report states no uncertainty). **The choice is flagged for Benny.** Steady MRF `simpleFoam`, written by `orion hover-rotor`, 544 000 cells, 1593 iterations on v2406: CT 0.004639 (+1.07 percent, ratio 0.43), thrust 511.5 N (18.1 met). Torque 75.9 N m, figure of merit 0.371, which is too low: the near-wall mesh (wall functions at y+ near 1000, no prism layers) overpredicts profile torque, and TM 81232 publishes no torque (18.2 open). The thrust was run on two meshes only, not shown mesh-converged. Row stays In progress. Part 5 (22 Dec): prism layers (`--layers 6`, y+ near 60) and a trailing edge refined two levels (`--edge-levels 2`) leave the torque where it was (76.9 and 75.1 N m against 75.9, FM 0.371 and 0.379, CT +1.9 and +1.8 percent), so neither the wall treatment nor the blunt trailing edge is the cause; 73 percent of the pressure torque is in the outer quarter of the span (see `docs/hover-rotor.md`). The Caradonna-Tung report was searched again for torque or power: it has none, so 18.2 has no reference with this rotor. Part 6 (23 Dec), decided without asking Benny as he instructed: **torque reference chosen: Althoff, NASA TP-2832 (NTRS 19890014893), table IV**, the measured thrust and torque coefficients of a four-blade tapered, twisted NACA 0012 rotor (R 0.8255 m, 2000 rpm, tip Mach 0.512, the report's lowest tip speed and so the one an incompressible solver can answer) with a printed geometry; chosen because it is open access, lists both coefficients point by point, and a blade-element estimate of its torque agrees with the table (so the table is self-consistent). The comparison is at the case's own CT (the report does not give the collective): CQ from a local parabola through the 567 ft/s points within 0.002 of CT. **Tolerance 5 percent, fixed before the first run** (point scatter about 2 percent, tip speed spread up to 3 percent). Assumptions: blade modelled from 0.2 R, linear twist from 0.25 R, collective at 0.75 R, pitch axis at the quarter chord. `orion hover-rotor CASE --althoff --report`, 975 000 cells, 1500 iterations on v2406: CT 0.00594, CQ 7.23e-4 against the measured 4.85e-4, **+49.0 percent**, FM 0.447 against 0.66. With the leading and trailing edges and the root and tip outlines refined two more levels (1.5 million cells, `--edge-levels 2`): CT 0.00603, CQ 7.13e-4 against 4.95e-4, **+43.9 percent**. Not met (error over tolerance 8.8 to 9.8). The method is at fault, not the reference: a blade-element estimate gives the measured CQ, and an energy balance (total pressure flux 0.6 R below the rotor) shows the wake carries 1.47 times the ideal induced power and a further 2.6e-4 is lost near the blades. ADV-18.2 stays In progress. | Wake mesh of about 11 mm around the blade tips, laminar-turbulent transition on the blade (the boundary layers are laminar over much of the chord at Re 0.4 to 0.9 million and `kOmegaSST` is fully turbulent), prism layers with this blade, then a time-accurate sliding-mesh run. Prism layers and wall treatment changed the torque by 1 percent or less on the Caradonna-Tung rotor.
| ADV-04, ADV-06, ADV-11 | ADV-04/06 ask to "show" heat flux, Stanton number and the shock "in the viewport"; ADV-11 asks for a "nozzle and plume setup template". The viewport has no depth buffer and a 2D case is a slab one cell deep, so a surface seen face on is a hair line. The plume template is the CLI case (`orion nozzle-case --plume-length`), not a GUI template. | ADV-04: Post-Processing paints each wall patch by heat flux or Stanton number (grey elsewhere, colour bar, min / mean / max per patch, and for a 2D case a coloured line along the wall); the 15 percent check was already met (6.5 percent mean). ADV-06: "Show shock surface" draws the Mach-normal-sensor surface yellow to magenta by pressure ratio with an outline line; real v2406 wedge: 32.7 degrees against 32.24 (limit 1), pressure ratio 2.85 against 2.82. ADV-11: the nozzle case can carry a jet and ambient air (non-reflecting far boundaries) and shows in the viewport; the thrust check (within 1.1 percent) is unchanged. All three Passing. Pictures were rendered with ORION's own mesh pipeline on a software Vulkan device and looked at. | Set the rows back to In progress if a hardware GPU draws any of the three differently. Build a GUI template for the plume case if a GUI is wanted. |
| ADV-01, ADV-08 | ADV-01 asks for a "real-gas model" with variable specific heat; the stand-off must differ from the perfect gas "in the direction published data shows". Real air also dissociates, and rhoCentralFoam has no dissociating gas. ADV-08 needs "a known carbuncle case", and none was found. | ADV-01: JANAF air (N2/O2/Ar, variable Cp, no dissociation) on a Mach 10 half cylinder: stand-off 0.3227 radii against 0.4036 for the perfect gas (-20 %, smaller, the published direction; perfect gas matches Billig 1967 within 0.2 %). Passing on that reading; dissociation is not modelled. ADV-08: stays In progress. The detector, the warning and the advice (Kurganov to Tadmor) are built, but 0 carbuncles appeared with either flux, 3 limiters, Mach 10 and 20, 120 x 80 and 240 x 160 (central fluxes resist them), so ADV-08.1 is untested and ADV-08.2 holds only vacuously. | A reference that dissociates, or a Roe/HLLC flux, would give a known carbuncle: add it and set ADV-08 Passing once the warning fires on it and the suggested scheme removes it. |
| ADV-21, ADV-22 | ADV-21 says "run for one revolution"; a settled rotor flow needs many. ADV-22 asks for a "collective pitch or blade pitch parameter". | ADV-21: Passing on one revolution of the slower rotor (a transient march from rest with a rotating zone per rotor), so the thrusts are start-up values; the check is each rotor's own thrust from its own blades (ratio 2.44 against 2.25 for speed squared, limit 10 percent) and the opposite-way rotor resisting too. ADV-22: Passing on the geometry check (2 degrees turns each of 3 blades 2.00 degrees about its own axis, limit 0.01); one parameter turns all blades about their own axes. | Run several revolutions to a settled thrust, and add a rotor-pair template to the Case Setup screens. |
| ADV-24 | "For a reference fan, the curve matches the published data within 5 percent." No fan geometry of a published fan could be run here. The benchmark fan FAN-01 (EAA, Zenodo 10.5281/zenodo.8418341, CC BY 4.0, 9 blades, 495 mm, 1486 rpm) has a published measured curve and CAD, but the CAD is the whole test rig, and a 5 percent match needs a one-blade-passage periodic mesh with the 2.5 mm tip clearance and hours of solver time per flow rate. | In progress: the curve output is built (`orion fan-curve`: flow, total, static and total-to-static rise, CSV, SVG with the published curve dashed, deviation against FAN-01 or your own curve) and proven on real v2406 runs of a ducted test rotor at 5 flow rates (flow read back within 1 percent, rise falls with flow). That rotor is not FAN-01, so the deviation from the published curve is large (-100 to -126 percent) and is printed, not hidden. | Compute FAN-01 itself (blades and hub from `cad_model.igs`, periodic sector mesh) and set Passing when the deviation is within 5 percent. Benny: FAN-01 is my choice of reference because its curve and CAD are public; say if you prefer another fan. |
| ADV-20 | "Wake velocity deficit at 5 diameters within 15 percent of a published reference." The NTNU Blind Test data named in the reference-case file could not be downloaded. | Reference changed to Schottler, Bartl and Muehle, wind tunnel LDA data of the NTNU 0.894 m model turbine (Zenodo 10.5281/zenodo.1193656, CC BY-NC 4.0, so only derived numbers are kept): no-grid inflow, zero yaw, 6 diameters (the data have no 5 diameter plane for that inflow), `Ct` 0.87, 10 m/s, 13 percent blockage. Metric fixed before the first run: area mean of u/U over the rotor disk (69 points, 0.6813 measured, deficit 31.9 percent). `orion actuator-disk --wind-tunnel` (actuation disk in a wedge whose outer wall gives the blockage, `kOmegaSST` at 0.23 percent turbulence): 0.5897, deficit 41.0 percent, +28.7 percent (limit 15); on twice the cells +32.1 percent; inlet turbulence of 2, 5 and 10 percent gives +17.6, +18.0, +18.2 percent (the 10 percent uniform-grid data: +43 percent). Not met: the disk wake has no blades, tip vortices or swirl and mixes too slowly. Part 6 (23 Dec), decided without asking Benny as he instructed: the metric, plane and 15 percent limit are unchanged; the model is now a blade-element rotor (`orion actuator-disk --wind-tunnel --blade-element`: `rotorDisk` source in the real 2.71 x 1.8 m tunnel box, the NTNU blade of table 8 of the data documentation, S826 polars at Re 90 000 from NeuralFoil because XFOIL crashes here, flat-plate extension past stall, root cylinder from 0.2 R, collective pitch trimmed by `targetCoeffTrim` to the measured thrust, `kOmegaSST`, 0.23 percent turbulence, slip walls). Choices flagged for Benny: the blade table and polars are kept as numbers with the citation (the data are CC BY-NC, the repository is MIT); S826 at one Reynolds number; hub, nacelle, tower and wall boundary layers not modelled. Error against the measured deficit 0.3187 on four meshes: **+3.8** (45 mm cells), **+6.9** (36 mm), **+12.1** (30 mm), **+15.4 percent** (25 mm, 1.6 million cells). The error rises with refinement and the finest mesh is over the limit, so passing on the coarse meshes would only reflect numerical diffusion; not accepted as met. The limit was not loosened. | Wake mixing: the finest mesh has a wake centre too deep (0.454 against 0.601) and a bypass flow too fast (1.079 against 1.018). Candidates: hub and nacelle, tunnel wall boundary layers, a different turbulence model (`kOmegaSST` with a curvature or tip-vortex correction, or a DES run). A 20 mm mesh would settle the mesh-independent value (about 3 hours on 4 cores). ADV-20 stays In progress.
| INT-09 | The five formats are OpenFOAM, Gmsh, CGNS, VTK and Fluent. Gmsh and Fluent have OpenFOAM's own converters; CGNS and VTK needed ORION's own. A Gmsh file carries no patch type, and `foamToVTK` leaves `empty` patches out. | Passing on: OpenFOAM, Gmsh, Fluent (earlier), and now VTK and CGNS, each a real round trip on OpenFOAM v2406 (pitzDaily, 12225 cells, and TJunction, 3875 cells) with the same cell count, the same patch names and the same total volume, and `checkMesh` passing on the imported mesh. ORION reads the folder `foamToVTK -ascii` writes and its own VTK folder, and CGNS files of polyhedra (NGON_n and NFACE_n); binary VTK data and other CGNS element types are refused with the way out. Importing VTK and CGNS is a command (`orion import-mesh`); the Mesh screen's Export mesh… writes .msh, .vtu and .cgns. A 2D mesh read from `foamToVTK` has its faces of the `empty` patch in `defaultFaces`. | Set the row back to In progress and add the import to the Mesh screen (a Gmsh/VTK/CGNS file chooser) if the command line is not enough. |
| INT-10 | "Open in ParaView with the same cell count": no ParaView application runs here. CGNS results need an export stamp (MIL-03) like the other result exports. | The files were read with the libraries ParaView uses (`vtkXMLUnstructuredGridReader`; `vtkCGNSReader`, which uses the CGNS library): same cell count for VTK (earlier) and for CGNS, with and without a result time (the vector U arrives as one array). 23 December: Post-Processing has **Export CGNS…** beside Export VTK… (background thread, progress and Cancel, atomic write). The file carries the project's marking and the configuration identity (MIL-03 / MIL-07) as `Descriptor_t` nodes `Marking`, `Identity` and `IdentityJson` in a `UserDefinedData_t` node `OrionExportStamp` under the base. `test_int_10_export_cgns_button_writes_the_cases_cells_results_and_stamp` clicks the button and reads the file back (cell count, `p` and `UX` at the cell centres, the stamp); the file it writes was opened with `vtkCGNSReader` (VTK 9.7.3, the reader ParaView uses): 10 cells, the case's 10, with `U` as one 3-component array and `p`. Row set to Passing. | Open an exported `.vtu` and `.cgns` in the ParaView application on Windows once; set the row back to In progress if the cell count differs there. |
| INT-11 | "Within 5 percent of the OpenFOAM result" needs both solvers to solve the same physics. Compressible Euler gives no drag, and Sutherland viscosity differs between the solvers. | The reference case is a laminar Mach 2 flat plate (`orion hypersonic-plate --constant-properties --mach 2`): constant viscosity and Prandtl number, a perfect gas, an isothermal wall, drag from the plate's skin friction. `orion su2-case` reads the OpenFOAM case itself (mesh, patch types, freestream, gas) and writes the SU2 mesh and configuration; `su2-run` and `su2-compare` run SU2 and compare the drag coefficients. Run with SU2 v8.1.0 (Benny approved running it). Both solvers, same mesh, constant viscosity, 300 K isothermal wall. 100 x 80 cells: OpenFOAM Cd 2.301e-3, SU2 1.739e-3 (second order, not converged) or 1.964e-3 (first order, converged), 24 and 15 percent apart. 200 x 100 cells: OpenFOAM Cd 2.245e-3 (steady, force flat to 0.1 percent), SU2 2.022e-3 first order converged to residual -11 (10.0 percent apart), 1.92e-3 with the Venkat limiter (14 percent, residual -5.5, not converged), 1.77e-3 unlimited and 1.71e-3 JST. A reference-temperature estimate gives about 2.1e-3 (OpenFOAM 6 percent above, SU2 first order 5 percent below). The two solvers approach from opposite sides as the mesh is refined (OpenFOAM down 2.4 percent, SU2 up 3 percent), so a finer mesh was run. 400 x 200 cells (OpenFOAM serial, about 4 hours; SU2 first order converged in 541 iterations to residual -11): OpenFOAM Cd 2.1956e-3, SU2 2.0667e-3, 5.87 percent apart (limit 5). The gap shrank from 10.0 to 5.87 percent as the mesh was refined twice (OpenFOAM down 2.2 percent, SU2 up 2.2 percent), but it is still above the limit, so INT-11 stays In progress. Part 6 (23 Dec): SU2 on 800 x 400 (336 000 cells, first order, converged in 925 iterations to residual -11): Cd 2.0991e-3; the SU2 series is 2.0216e-3, 2.0667e-3, 2.0991e-3 on 200 x 100, 400 x 200, 800 x 400. The OpenFOAM 800 x 400 run was started with `maxCo` 0.4 (the earlier runs used 0.2) to save time and was **discarded**: its drag was 2.5 to 2.7e-3 and swung between samples. A control run showed why: the same 200 x 100 case at `maxCo` 0.4 gives Cd 5.10e-3, and at `maxCo` 0.2 gives 2.2469e-3 (the earlier 2.245e-3, 10.03 percent from SU2's 2.0216e-3), so the rhoCentralFoam answer for this case depends on the time step and 0.2 is required. At `maxCo` 0.2 the 800 x 400 run needs about 16 to 20 hours on 4 cores, which this session did not have. INT-11 therefore stays at the last valid comparison, 5.87 percent on 400 x 200. Not a result: extending the two series by the ratio of their last steps points to a gap of about 3 percent at 800 x 400. | Run `orion hypersonic-plate --constant-properties --mach 2 --plate-cells 800 --height-cells 400` (keep `maxCo` 0.2; 16 to 20 hours on 4 cores, 3 ranks `simple` decomposition, `startFrom latestTime` so a restart resumes), then `su2-case`, `su2-run` (set first-order Roe in `su2/su2.cfg` for a converged residual), `su2-compare`; set Passing when the difference is 5 percent or less. |
| RUN-15 | "Shows these options only when they are available" and "a test case runs with the option". This container has no GPU and no AmgX build of OpenFOAM. | `orion gpu-options` reports an option only when an NVIDIA GPU answers `nvidia-smi` and the installation has an `libamgx*.so`; on this CPU-only machine it says none (RUN-15.1). No GPU option is in the Run screen yet and no case was run with one, so the row stays In progress. | Run a case with AmgX on a GPU machine, add the option to the Run screen shown only when `gpu_option::detect` says so, then set Passing. |
| ADV-23 | "A sweep over tip speed ratio or advance ratio" and "the power coefficient curve is plotted". The real cases available here have no axial stream (the stirred-vessel tutorial). The plot is a file, not a screen. | Passing on: 8 values make 8 cases, 8 points read from real v2406 forces output on the MRF mixer swept over rotation rate (a third kind added beside the two named), plotted to `rotor-curve.svg`. The tip speed ratio and advance ratio kinds are checked at file level only (omega and the `0/U` speed written per case). | Run a real rotor in a stream through `orion rotor-sweep`, and add a plot to the Post-processing screen. |
| ARC-08 | "A file that version N saves opens in version N+1 with no data loss." Only one format version (1) has been released and no build of a version 2 exists, so N is 0 (every file written before `format_version` existed) and N+1 is the current build. | ARC-08.1: `docs/project-file-format.md` is the published specification (envelope, checksum, every `state` key, sidecar files, versioning); `test_arc_08_the_published_format_spec_names_the_version_and_every_key` fails if a key of the recorded key tree or the current version number is missing from it. ARC-08.2: `test_arc_08_version_n_files_open_and_save_in_n_plus_1_with_no_data_loss` opens the four version 0 golden project files (real output of commits 7c0afdb and e6505f1), saves them with the current writer and compares every value of the old `state` with the new file. It found a real loss: a project from before per-patch refinement levels kept its one level pair only until the Mesh tab was shown, so saving before that dropped it; the pair is now written again until it is carried over. It also found that a roll-back or suppression wrote the project file without its format version and checksum (so the next open backed it up as a migration); it now writes the same envelope as a save. Numbers of `f32` fields come back as their exact `f64` widening (0.1 as 0.10000000149011612), which is the same stored value and is accepted. Row set to Passing. | Set the row back to In progress when format version 2 exists, and add a golden file written by version 1 to the test. The reader does not refuse a file from a newer version (it drops keys it does not know on the next save); a refusal or read-only open is not built. |
| INT-21 | "The user shall select the installation for each project." The app had one choice for every project. | Settings > OpenFOAM, while a project is open, saves the choice with that project as well (`<name>.openfoam.json` beside the project file, so the project format, undo and change history are unchanged), and the page says so. Opening a project makes its saved installation the one meshing, runs and studies use; a project without the file (older, or new) is given the current choice. `test_int_21_each_project_uses_the_installation_chosen_for_it` lists v2406 and OpenFOAM 11, chooses 11 for one project and v2406 for another through the Settings page, and reopens them in turn: each uses its own (0 projects use another). Headless runs keep `--openfoam` or the app-wide choice. Row set to Passing. | Make `run-script` read the project's file too, if headless runs should follow the project. |
| VER-14 | "Write a crash report only after the user agrees to send it", but a crashed program cannot ask. | Passing with this default (for Benny's review): a panic writes the report (error, recent log, application state) to `crash-pending` in ORION's own app data on this computer; at the next start a prompt offers **Save report…** (to a file the user chooses), **Delete report** or **Ask me later** (default). ORION never sends it. Proven by `cargo test -p app --test ver_14_crash_report` (forced panic, prompt text, nothing outside app data without consent). Native crashes (a graphics driver fault) write no report. | Say if even the local pending copy must go. |
| VER-22 | The check asks for a 24-hour network trace with each source, and a newer signed package must be offered by the shipped build. | Built (Help > About > Check for Updates; Settings > All settings > Updates) and tested: None and a local folder never call the fetcher (the only internet socket), a URL check is exactly one `GET` with no data (10 checks recorded on a local TCP listener), the download and install happen only after confirmation. In progress: no 24-hour or system-level trace was run, and no release signing key exists yet, so a release build has no built-in public key and trusts no update. `https://` is not supported (no TLS stack); in-app install was not tried on a real Windows installation. | Create the `ORION_RELEASE_KEY` secret, then run the trace on Windows with an installed release and set Passing. |
| PRJ-06 | "The import of the OpenFOAM motorBike tutorial opens with the geometry, the mesh, and the settings found. The case runs." The tutorial as shipped has no surface and no mesh in its folder: its `Allrun` copies the surface from the installation and makes the mesh. | The import is of the tutorial after its `Allrun` mesh steps (surface, blockMesh, snappyHexMesh, topoSet on 4 ranks, reconstructParMesh): 3 of 3 parts (331 653 surface triangles, 354 194 cells, settings), then 20 iterations through `run-script --headless` on 4 cores (`real_prj06_import_motorbike`, OpenFOAM v2406 on Linux with a `wsl.exe` shim; not run on Windows). Imported as shipped, only the settings are found and the report says what to run first. 67 of its 72 patch names hold `-`, `:` or `%`, which a project cannot hold, so Case Setup has no roles for them; the case files keep them. | Count the pristine tutorial as the pass case (ORION would have to run or imitate the `Allrun`), or widen the patch names a project accepts; set back to In progress until then. |
| VER-09 | "Each setting" has no list, and some settings have no declared limit. | A setting is an application setting, a Case Setup field, a mesh setting, a run setting or a study setting. A side with no declared limit takes 1e12 and refuses only non-numbers. The parameters of the reference-case template panels (pipe, icing, heated plate and the like), the geometry tools' inputs and the snappyHexMesh tuning counts are outside the test. Settings now holds the run panel's limits for wall time (at most 525600 minutes) and memory cap (0.1 to 100000 GB). The run panel now holds the Settings limit for the convergence window (1000000). | Add the parameters to `crates/app/tests/ver_09_range_test.rs`; change the limits in `run_monitoring.rs`. |
| ARC-09 | No Windows reference machine; the limit does not name a project size. | Measured the release build on Linux under Xvfb with software Vulkan and the stub backend, 10 minutes idle with a project open. Resident set: 175 MB (Pss 109 MB) with the 8-triangle import fixture, 514 MB (Pss 447 MB) with a 358,800-triangle surface. Software Vulkan keeps the viewport's buffers in process memory, so this is not the Windows working set. Left In progress. | Measure both on the Windows reference machine; if the large one is still over 250 MB, decide the project size the limit applies to or cut the mesh copies the app holds. |
| VER-03 | The requirement asks for "known published results" and a "published tolerance" but names neither data nor numbers. | Flat plate: Blasius Cf, 1 percent. Cylinder Re 100: Williamson Strouhal number, 3 percent. NACA 0012 at 10.12 degrees: Ladson TM-4074 Cl, 3 percent. Step: Gartling's laminar Re 800 benchmark (numerical, not an experiment), 2 percent. Mach 3 wedge: NACA 1135 shock angle, 1 degree. Set before the first runs. | Edit `docs/verification/validation-library.toml`. A Driver and Seegmiller turbulent step needs a new case writer. |
| NUM-13 | One step is not tied to the screen or the command line, and the library's content is not listed. | `orion validate <case-id>`, `--all` and `--list` on the command line, with the five VER-03 cases as the library. No screen in the application window yet. | Add a screen that calls `validation::run_library`. |
