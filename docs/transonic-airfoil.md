# Transonic airfoil, density-based or pressure-based (ADV-12)

`orion transonic-airfoil CASE --solver density-based|pressure-based` writes the reference case:
inviscid NACA 0012, Mach 0.8, 1.25 degrees, a 20-chord O-grid, gamma 1.4, freestream pressure and
temperature on the outer boundary, a slip airfoil. Run `blockMesh`, the solver
(`rhoCentralFoam` or `rhoPimpleFoam` with `transonic yes`) and
`postProcess -func writeCellCentres -latestTime` in the folder, then
`orion transonic-airfoil CASE --solver ... --report` prints both shock positions, Cl and Cd.
The extra options `--mach --alpha --transits --sector-cells --radial-cells --outer-radius`
change the case. Code: `meshing::transonic_airfoil`. Real test (opt-in):
`crates/meshing/tests/real_adv_12_transonic.rs`.

## Which choice

- Density-based (rhoCentralFoam, Kurganov fluxes, vanLeer reconstruction): right shock positions
  on 24 576 cells. Explicit: the smallest cell sets the time step (about 1.2e-6 s here).
- Pressure-based (rhoPimpleFoam): implicit, much larger steps, but smeared. On 24 576 cells it
  loses a third of the lift and puts the upper shock 0.035 chord upstream. It needs 73 728 cells
  (192 x 96 x 4) to come within 2 percent chord.

## Measured on OpenFOAM v2406 (cloud container, 40 chord transits)

| Case | Cells | Upper shock x/c | Lower shock x/c | Cl | Cd |
| --- | --- | --- | --- | --- | --- |
| Reference (Vassberg and Jameson 2010) | | about 0.62 (assumed) | | 0.3562 | 0.02269 |
| rhoCentralFoam | 24 576 | 0.6231 | 0.3557 | 0.3206 (still rising) | 0.0248 |
| rhoPimpleFoam | 24 576 | 0.585 | 0.417 | 0.214 (20 transits) / 0.23 (100) | 0.022 |
| rhoPimpleFoam | 73 728 | 0.6014 | 0.3925 | 0.2535 (still rising) | 0.0207 |

## Findings

- Lift starts impulsively and the start-up vortex leaves slowly (Wagner effect): Cl is still
  creeping up at 40 transits (density-based 0.292 at 21, 0.321 at 40). Starting the density-based
  run from the pressure-based field reaches 0.320 in 22 transits instead of 40.
- The pressure-based loss is not a scheme choice: vanLeer, linearUpwind with limiters, three outer
  correctors and `fixedFluxPressure` on the airfoil all end at Cl 0.22 to 0.23 on 24 576 cells.
  Central convection is unstable at the shock. A Mach 0.55 check (no shock) gives Cd 0.0047 where
  inviscid theory gives 0, so it is dissipation, and it shrinks with the mesh (Cl 0.1375 to 0.1497
  for four times the cells).
- Local time stepping (`localEuler`) from the uniform field blows up in the first pressure solve.
  Courant limit 4 in the adjustable-step run diverges. Courant 1 is the working limit.
- The reference shock position (0.62) is the commonly reported Euler value; no citation was
  located. It is assumed, in `REFERENCE_UPPER_SHOCK_X_C`, for review.
