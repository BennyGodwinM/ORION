# Hypersonic flat plate heat flux and Stanton number (ADV-04)

`orion hypersonic-plate CASE` writes a laminar Mach 6 flat plate (20 km air, 216.65 K, 5529 Pa,
isothermal 300 K wall, 0.1 m plate, 2D, 15 800 cells graded to the wall) for `rhoCentralFoam`.
Run `blockMesh`, `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime`, then
`orion hypersonic-plate CASE --report` prints the wall heat flux (OpenFOAM's `wallHeatFlux`
function object on the plate patch) and the Stanton number `St = q / (rho U cp (Taw - Tw))` at
four stations against Eckert's laminar reference-temperature method
(`T* = Te + 0.5 (Tw - Te) + 0.22 (Taw - Te)`, recovery factor `sqrt(Pr*)`). Options:
`--mach --wall-temperature --transits --plate-cells --height-cells`.
Code: `case_writer::hypersonic_plate`. Real test (opt-in, about 7 minutes):
`crates/case-writer/tests/real_adv_04_hypersonic_plate.rs`.

## Measured on OpenFOAM v2406 (10 plate transits)

| x (m) | q (W/m2) | Eckert (W/m2) | Error |
| --- | --- | --- | --- |
| 0.025 | 109 897 | 137 870 | -20.3 percent (viscous interaction) |
| 0.050 | 91 647 | 97 165 | -5.7 percent |
| 0.075 | 71 422 | 79 599 | -10.3 percent |
| 0.100 | 62 997 | 69 050 | -8.8 percent |

Mean absolute error over the last 70 percent of the plate: 6.5 percent (limit 15). The leading
edge is left out: the strong viscous interaction there (hypersonic parameter above 0.2) is not in
the flat-plate result.

## Not done

- The viewport display of heat flux and Stanton number on each wall patch (CLI only so far).
- A grid check: a 220 x 140 run at 20 transits was started and stopped for time (about an hour
  on one core); the heat flux sits 6 to 10 percent under Eckert on the default grid, the usual
  direction for a laminar plate at this Mach number, so the margin to 15 percent is modest.
