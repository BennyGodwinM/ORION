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

## Not done

The shock surface in the 3D viewport (the detector works on cell centres and pressure and is
ready to feed it), and 3D cases (the detector assumes the 2D strip layout).
