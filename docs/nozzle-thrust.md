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

## Not done

The plume (free expansion beyond the exit with the ambient pressure as the far field), an
axisymmetric nozzle, and a GUI template; the case is CLI only.
