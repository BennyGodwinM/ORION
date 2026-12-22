# Wedge shock detection (ADV-06)

`orion wedge-shock CASE` writes a Mach 3, 15 degree ramp (inviscid, `rhoCentralFoam`, 2D, 0.5 mm
cells). Run `blockMesh`, `rhoCentralFoam` and `postProcess -func writeCellCentres -latestTime`,
then `orion wedge-shock CASE --report` detects the oblique shock in the pressure field and prints
its angle and strength against oblique shock theory (theta-beta-Mach, weak solution, gamma 1.4).
Options: `--mach --theta --cell`. Code: `meshing::wedge_shock`; real test (opt-in, about 5
minutes): `crates/meshing/tests/real_adv_06_wedge.rs`.

Detector (`detect_shock`): in vertical strips two cells wide, from 20 to 85 percent of the ramp,
the shock is the first place from the top where the pressure passes halfway between the
freestream and the theoretical plateau; a least-squares line through those points gives the
angle, and the median pressure between the ramp and the shock gives the strength.

## Measured on OpenFOAM v2406

Shock angle 32.27 degrees against theory 32.24 (limit 1 degree); pressure ratio 2.822 against
2.822 (the plateau is taken from the cells; theory from the normal Mach number).

## The shock as a surface in the viewport

Post-Processing > "Wall heat flux and Stanton number" > "Show shock surface" finds the shock in any
compressible result (2D or 3D; it needs `p`, `U`, `T` and the case's gas) and draws it over the
surface, yellow where the pressure ratio across it is low to magenta where it is high, with a line
(the viewport outline) so a one-cell-deep 2D sheet is visible seen face on. The line under the
controls reads, for the wedge: `Shock: 5158 triangles, centre (0.071, 0.032, 0.001) m; angle to
the flow 32.7 degrees (median); pressure ratio 2.85 on average, 3.67 at most.`

Method (`post_processing::shock_surface`): the Mach-normal sensor `M_n = U . grad p / (c |grad p|)`
(Pagendarm and Seitz; used by Lovely and Haimes 1999). The surface `M_n = 1` is cut out of the mesh
(the iso-surface of PST-03) and kept where `|grad p|` is at least 0.2 of the largest in the case
(the "Shock threshold" field). The pressure ratio is found by walking from each triangle's cell
along the gradient, both ways, until the gradient has died away (5 percent of the largest). The
angle is that between a plane fitted through the triangles around each one and the flow upstream
of it, and the quoted value is the area-weighted median (the ends of the sheet, where it meets a
wall or the domain edge, would pull a mean). A central-difference gradient across a layer three
cells thick is biased toward the grid axes (34.5 degrees at 32.2 on this Cartesian mesh), which is
why the normal comes from the sheet's own plane.

Real v2406 wedge: 32.7 degrees against theory 32.24 (limit 1), pressure ratio 2.85 against 2.82;
the opt-in test `real_adv_06_the_wedge_shock_surface_is_found_by_the_screen` in the app crate
opens the solved case in the screen and checks both. No shock (uniform flow, an incompressible
case, no `T`) gives a line saying why and what to do.

## Not done

A shock on an unstructured 3D case (the sensor and the plane fit are mesh independent, but only
the Cartesian wedge and the nozzle plume were run).
