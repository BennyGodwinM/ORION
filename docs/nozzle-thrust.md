# Nozzle template and thrust check (ADV-11)

`orion nozzle-case CASE` writes a converging-diverging nozzle from the nozzle pressure ratio and the
ambient conditions: a planar half-nozzle (the axis is a symmetry plane), inviscid `rhoCentralFoam`,
a total-pressure and total-temperature inlet, slip walls and an extrapolated supersonic exit.
Options: `--pressure-ratio` (default: the design ratio of the area ratio, 10.65 for area ratio 2),
`--ambient-pressure`, `--area-ratio`. Run `blockMesh` and `rhoCentralFoam`, then
`orion nozzle-case CASE --report` (same options) prints the exit-plane thrust
`F = integral(rho u^2 + p - pa) dA` and mass flow against the isentropic values (quasi-1D:
`mdot ue + (pe - pa) Ae`). Code: `meshing::nozzle_thrust`; real test (opt-in, about 3 minutes):
`crates/meshing/tests/real_adv_11_nozzle.rs`. A pressure ratio that puts a shock inside the nozzle
(supersonic exit needs about 1.96 for area ratio 2) is refused with the fix.

## Measured on OpenFOAM v2406

| Pressure ratio | Thrust vs isentropic | Mass flow vs isentropic |
| --- | --- | --- |
| 6 (overexpanded) | -1.05 percent | -0.55 percent |
| 10.65 (design) | -0.57 percent | -0.31 percent |
| 20 (underexpanded) | -1.08 percent | -0.71 percent |

Limit 3 percent. Finding: a sharp throat corner (straight convergent and divergent walls meeting
at the throat) cut the mass flow 3.7 percent and the thrust 4.2 percent; rounding the throat (a
cosine convergent wall tangent to the axis at the throat and a parabolic blend into the 8 degree
divergent wall over half the convergent length) brought them to under 1.1 percent.

## The plume

`orion nozzle-case CASE --plume-length 8` (exit half-heights; `--plume-height` sets the ambient
region, default 4) adds two blocks after the exit: the jet itself and the ambient air above it, out
to non-reflecting boundaries at the ambient pressure and temperature (`top`, `end`); the exit is no
longer an outlet, so the jet finds its own exit pressure. The nozzle's outer wall at the exit is a
slip wall. The thrust and mass flow checks above read the cells at the exit plane and work the same
with a plume. The 2D plume is an inviscid, planar jet (no entrainment from the viewport's side).
Open the solved case in Post-Processing: colour by `U` to see the jet, "Show shock surface" to
outline the barrel shocks and the Mach disk of an underexpanded jet (see wedge-shock.md for the
method). Seen on real v2406 (plume 8 exit heights long): at the design ratio (10.65) the jet is shock free
and the shock line says so; at 20 (underexpanded) the jet is still expanding at 8 heights and has
no shock yet (the line says so; an expansion is not reported); at 4 (overexpanded) the lip shock
runs from the exit lip down to the axis, ends in a strong (magenta) Mach-disk-like stem on the axis,
and weaker shocks follow (3096 triangles, pressure ratio 2.25 on average, 6.3 at most).

## Not done

An axisymmetric nozzle and a GUI template; the case is CLI only.
