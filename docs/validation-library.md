# Validation library

The validation library holds five reference cases with published data. One command writes the case,
meshes it, solves it and compares the result with the published value.

```text
orion validate --list                    the cases, published values, tolerances and citations
orion validate <case-id> [--into DIR]    one case
orion validate --all     [--into DIR]    every case
```

The option `--openfoam <distribution>:v2406` chooses the installation. The cases need OpenFOAM
v2406. Without `--into`, the case files go to a new `validation-run-<n>` folder in the current
folder. Each case keeps its files, `mesh.log` and `run.log` there.

Standard output is a tab-separated table: case, measured, published, difference, tolerance, PASS or
FAIL, quantity and citation. Progress and errors go to standard error. The exit code is 0 when every
case passes, 1 when a case fails or cannot run, and 2 for an unknown case.

The published values, tolerances and citations are in
`docs/verification/validation-library.toml`, which is built into the program. The case writers and
measurements are in `crates/app/src/validation_cases.rs`.

## Results on OpenFOAM v2406 (23 December 2026, one core each)

| Case | Quantity | ORION | Published | Difference | Tolerance | Time |
| --- | --- | --- | --- | --- | --- | --- |
| `flat-plate` | Cf at x = 0.5 m, Re_x = 5e4 | 0.002973 | 0.0029696 (Blasius) | +0.13 % | 1 % | 34 s |
| `cylinder` | Strouhal number, Re = 100 | 0.1641 | 0.1643 (Williamson 1996) | -0.12 % | 3 % | 4 min |
| `airfoil` | NACA 0012 Cl, 10.12 degrees, Re = 6e6 | 1.0506 | 1.0707 (Ladson 1988) | -1.88 % | 3 % | 6 min |
| `backward-step` | reattachment x1 / S, Re = 800 | 12.09 | 12.20 (Gartling 1990) | -0.88 % | 2 % | 3 min |
| `wedge` | shock angle, Mach 3, 15 degrees | 32.21 | 32.24 (NACA 1135) | -0.03 degree | 1 degree | 1 min |

The real test `crates/app/tests/real_validation_library.rs` (opt-in) runs `orion validate --all`.

## What each case is, and its limits

- The tolerances were set before the first run of each case.
- The step case is a numerical benchmark, not an experiment. The turbulent step of Driver and
  Seegmiller is not in the library. The first mesh (24 cells per step height) gave 11.92, outside
  the tolerance. The mesh was refined to 40 cells, which gives 12.09. The tolerance did not change.
- The airfoil uses Spalart-Allmaras with a wall function valid at any y+. Its pressure residual
  levels off near 4e-4. The lift is taken as the mean of the last 200 steps, and must be settled
  within 0.5 percent.
- The cylinder is two-dimensional and laminar. The outer boundary is 30 diameters away.
- The wedge is inviscid with 1 mm cells. `docs/wedge-shock.md` describes the shock detector.
- There is no screen for the library in the application window yet.
