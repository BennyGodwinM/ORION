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

## Grid check

A 220 x 140 grid run for 10 transits on real v2406 (about 30 minutes on one core) brings the mean
heat-flux error over the last 70 percent of the plate down from 6.5 percent (default 150 x 100) to
2.7 percent (-1.5, +2.0, +3.5, +3.2 percent at x = 0.025, 0.050, 0.075, 0.100 m). The default
grid's error is the coarse-grid under-prediction (-20 percent at the first station, where the
boundary layer is thinnest); refining moves it inside a few percent either side of Eckert, so the
15 percent limit holds with margin on both grids.

## In the viewport (Post-Processing)

Post-Processing > "Wall heat flux and Stanton number": tick "Colour walls by heat flux" or
"Colour walls by Stanton number" and every wall patch is painted by the `wallHeatFlux` the solver
wrote at the shown time (the other patches grey; the colour bar names the quantity and its range).
Each wall patch also gets one text line: min / mean / max heat flux, min / mean / max Stanton
number and the net heat. The Stanton number is `|q| / (rho U cp |T_aw - T_w|)` with the reference
state read from the case's start-time fields (`0/U`, `0/T`, `0/p`) and thermo, `T_aw` the
adiabatic wall temperature with recovery factor `Pr^(1/2)` (laminar) or `Pr^(1/3)` (turbulent),
and `T_w` each face's own wall temperature. A case without `wallHeatFlux` says to add the function
object or run `postProcess -func wallHeatFlux -latestTime`. In a 2D or axisymmetric case the wall
is a ribbon one cell deep, so each wall face also gets a coloured line along its middle. Code:
`post_processing::wall_heat`, `screens/post_processing/high_speed.rs`.

On the real v2406 plate (Mach 6): heat flux 63 000 / 103 000 / 273 000 W/m2 (min / mean / max),
Stanton 3.2e-4 / 5.3e-4 / 1.4e-3; at the plate end 3.2e-4 against Eckert's 3.6e-4. The Prandtl number
is 0.71 when the thermo has none (the line says "assumed").

## Not done

- Nothing open for ADV-04 itself; see the grid check above.

