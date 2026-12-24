# VER-01: ORION runs compared with manual OpenFOAM runs

Test: `crates/app/tests/real_ver_01_tutorials.rs`. Measured 2026-12-24 with OpenFOAM v2406,
serial, on a 4-core Linux host. The test reaches OpenFOAM through a `wsl.exe` shim, so this is
not a measurement on Windows with WSL2. OpenFOAM 11 was not measured.

Result: **0 of 10 cases differ** (VER-01.1). All 132 compared values are identical.

## How each case was run

- **Application run:** `orion import-case`, then `orion run-script --headless --openfoam
  Ubuntu:v2406` on the imported project's case folder. This is ORION's meshing, pre-run check
  and `RunSession` (the one the Run screen uses). The Run button itself is not clicked.
- **Manual run:** a second copy of the tutorial; `blockMesh` when it has no mesh, then the
  solver named in `controlDict`, in a shell that sourced the bashrc.
- **Preparation** is identical for both copies. ORION has no step for `setFields`, `topoSet`,
  `transformPoints` or `extrudeMesh`, so those run before the import.
- The force cases get one added `forceCoeffs` function object.

| Case | Tutorial (under `$FOAM_TUTORIALS`) | Preparation and changes | Mesh in the application run |
| --- | --- | --- | --- |
| cavity | `incompressible/icoFoam/cavity/cavity` | — | ORION (blockMesh) |
| pitzDaily | `incompressible/simpleFoam/pitzDaily` | — | ORION (blockMesh) |
| airFoil2D | `incompressible/simpleFoam/airFoil2D` | copy `polyMesh.orig` to `polyMesh`; forces on `walls` | shipped mesh |
| aerofoilNACA0012 | `compressible/rhoSimpleFoam/aerofoilNACA0012` | geometry copy, `0.orig` to `0`, blockMesh, transformPoints, extrudeMesh, topoSet; forces on `aerofoil` | preparation |
| pimplePitzDaily | `incompressible/pimpleFoam/RAS/pitzDaily` | `endTime` 0.3 → 0.05 | ORION (blockMesh) |
| forwardStep | `compressible/rhoCentralFoam/forwardStep` | `endTime` 4 → 1; forces on `obstacle` | ORION (blockMesh) |
| damBreak | `multiphase/interFoam/laminar/damBreak/damBreak` | `0.orig` to `0`, blockMesh, setFields; `endTime` 1 → 0.5 | preparation |
| buoyantCavity | `heatTransfer/buoyantSimpleFoam/buoyantCavity` | — | ORION (blockMesh) |
| hotRoom | `heatTransfer/buoyantBoussinesqSimpleFoam/hotRoom` | `0.orig` to `0`, blockMesh, setFields | preparation |
| scalarTransport | `basic/scalarTransportFoam/pitzDaily` | — | ORION (blockMesh) |

## Tolerance

Relative difference at most 1e-6. Serial runs of the same files with the same binaries repeat
exactly, and the log prints residuals to 6 significant figures or more, so a larger difference
means something different was run. Both runs must also use the same solver, stop at the same
time and solve the same fields. For each field, the initial residual, final residual and
iteration count of its last solve in the last time step are compared. Where forces are written,
the last Cd, Cl and Cm are compared.

## Measured values

The table gives the initial residuals and force coefficients. The final residuals and iteration
counts, also identical, are printed by the test with `--nocapture`.

| Case | Quantity | Application | Manual | Relative difference |
| --- | --- | --- | --- | --- |
| cavity | Ux initial residual | 2.3091e-7 | 2.3091e-7 | 0.0e0 |
| cavity | Uy initial residual | 5.0684e-7 | 5.0684e-7 | 0.0e0 |
| cavity | p initial residual | 9.59103e-7 | 9.59103e-7 | 0.0e0 |
| pitzDaily | Ux initial residual | 1.21693e-4 | 1.21693e-4 | 0.0e0 |
| pitzDaily | Uy initial residual | 9.83823e-4 | 9.83823e-4 | 0.0e0 |
| pitzDaily | epsilon initial residual | 1.20858e-4 | 1.20858e-4 | 0.0e0 |
| pitzDaily | k initial residual | 2.26125e-4 | 2.26125e-4 | 0.0e0 |
| pitzDaily | p initial residual | 7.85893e-4 | 7.85893e-4 | 0.0e0 |
| airFoil2D | Ux initial residual | 5.36414e-6 | 5.36414e-6 | 0.0e0 |
| airFoil2D | Uy initial residual | 1.70803e-6 | 1.70803e-6 | 0.0e0 |
| airFoil2D | nuTilda initial residual | 1.22993e-3 | 1.22993e-3 | 0.0e0 |
| airFoil2D | p initial residual | 7.50514e-5 | 7.50514e-5 | 0.0e0 |
| airFoil2D | Cd | -1.707504e-1 | -1.707504e-1 | 0.0e0 |
| airFoil2D | Cl | 1.610928e0 | 1.610928e0 | 0.0e0 |
| airFoil2D | CmPitch | 1.394095e1 | 1.394095e1 | 0.0e0 |
| aerofoilNACA0012 | Ux initial residual | 6.7475162e-5 | 6.7475162e-5 | 0.0e0 |
| aerofoilNACA0012 | Uz initial residual | 3.8270987e-5 | 3.8270987e-5 | 0.0e0 |
| aerofoilNACA0012 | e initial residual | 9.9823709e-5 | 9.9823709e-5 | 0.0e0 |
| aerofoilNACA0012 | k initial residual | 4.8348171e-6 | 4.8348171e-6 | 0.0e0 |
| aerofoilNACA0012 | omega initial residual | 1.809611e-6 | 1.809611e-6 | 0.0e0 |
| aerofoilNACA0012 | p initial residual | 9.8201083e-5 | 9.8201083e-5 | 0.0e0 |
| aerofoilNACA0012 | Cd | 5.7816277e-4 | 5.7816277e-4 | 0.0e0 |
| aerofoilNACA0012 | Cl | 1.31937214e-20 | 1.31937214e-20 | 0.0e0 |
| aerofoilNACA0012 | CmPitch | -2.89081385e-5 | -2.89081385e-5 | 0.0e0 |
| pimplePitzDaily | Ux initial residual | 3.84074e-3 | 3.84074e-3 | 0.0e0 |
| pimplePitzDaily | Uy initial residual | 1.25614e-2 | 1.25614e-2 | 0.0e0 |
| pimplePitzDaily | epsilon initial residual | 3.32537e-3 | 3.32537e-3 | 0.0e0 |
| pimplePitzDaily | k initial residual | 4.87062e-3 | 4.87062e-3 | 0.0e0 |
| pimplePitzDaily | p initial residual | 2.55596e-2 | 2.55596e-2 | 0.0e0 |
| forwardStep | rho initial residual | 0e0 | 0e0 | 0.0e0 |
| forwardStep | rhoE initial residual | 0e0 | 0e0 | 0.0e0 |
| forwardStep | rhoUx initial residual | 0e0 | 0e0 | 0.0e0 |
| forwardStep | rhoUy initial residual | 0e0 | 0e0 | 0.0e0 |
| forwardStep | Cd | 5.139528e-2 | 5.139528e-2 | 0.0e0 |
| forwardStep | Cl | -4.817513e-2 | -4.817513e-2 | 0.0e0 |
| forwardStep | CmPitch | 8.054794e-2 | 8.054794e-2 | 0.0e0 |
| damBreak | alpha.water initial residual | 3.1566e-3 | 3.1566e-3 | 0.0e0 |
| damBreak | p_rgh initial residual | 1.35603e-4 | 1.35603e-4 | 0.0e0 |
| buoyantCavity | h initial residual | 4.95417e-4 | 4.95417e-4 | 0.0e0 |
| buoyantCavity | k initial residual | 3.66233e-4 | 3.66233e-4 | 0.0e0 |
| buoyantCavity | omega initial residual | 1.47392e-5 | 1.47392e-5 | 0.0e0 |
| buoyantCavity | p_rgh initial residual | 7.82938e-4 | 7.82938e-4 | 0.0e0 |
| hotRoom | T initial residual | 2.50535e-3 | 2.50535e-3 | 0.0e0 |
| hotRoom | Ux initial residual | 1.18503e-4 | 1.18503e-4 | 0.0e0 |
| hotRoom | Uy initial residual | 1.79954e-4 | 1.79954e-4 | 0.0e0 |
| hotRoom | Uz initial residual | 1.167e-4 | 1.167e-4 | 0.0e0 |
| hotRoom | epsilon initial residual | 1.46658e-5 | 1.46658e-5 | 0.0e0 |
| hotRoom | k initial residual | 9.36767e-5 | 9.36767e-5 | 0.0e0 |
| hotRoom | p_rgh initial residual | 1.51601e-2 | 1.51601e-2 | 0.0e0 |
| scalarTransport | T initial residual | 1.91857e-3 | 1.91857e-3 | 0.0e0 |

`rhoCentralFoam` solves its conserved fields with a diagonal solver, so `forwardStep`'s
residuals are zero. Its force coefficients are the meaningful comparison.

## Run times

| Case | Solver | Last time | Application (s) | Manual (s) |
| --- | --- | --- | --- | --- |
| cavity | icoFoam | 0.5 | 23 | 0 |
| pitzDaily | simpleFoam | 281 | 29 | 6 |
| airFoil2D | simpleFoam | 500 | 31 | 8 |
| aerofoilNACA0012 | rhoSimpleFoam | 668 | 55 | 32 |
| pimplePitzDaily | pimpleFoam | 0.05 | 39 | 12 |
| forwardStep | rhoCentralFoam | 1 | 50 | 25 |
| damBreak | interFoam | 0.5 | 27 | 2 |
| buoyantCavity | buoyantSimpleFoam | 1000 | 220 | 204 |
| hotRoom | buoyantBoussinesqSimpleFoam | 1000 | 33 | 10 |
| scalarTransport | scalarTransportFoam | 0.1 | 29 | 4 |

The whole test took 862 s. Application times include the project import, the installation
scan and meshing.

## Findings (fixed with this change)

1. **Wrong solver.** ORION knew only five solvers on v2406. A case naming `icoFoam`,
   `interFoam`, `buoyantSimpleFoam`, `scalarTransportFoam` or another solver was run with
   `simpleFoam`, although Case Setup writes several of these. The imported cavity tutorial
   failed with `simpleFoam exited with code 1`.
2. **Valid cases refused before the run.** The pre-run check asked every case for `p` and
   `div(phi,U)`. It refused `damBreak` and `scalarTransport` (no `0/p`) and `forwardStep`
   (no `div(phi,U)`).

## Limits still open

- An application outside ORION's solver lists is still run as `simpleFoam` without a message.
- On OpenFOAM 11, only the solvers with a matching `foamRun` module are mapped.

## Re-run

```bash
ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc \
  cargo test -p app --test real_ver_01_tutorials -- --nocapture
```

`ORION_VER01_ONLY=cavity,damBreak` runs a subset.
