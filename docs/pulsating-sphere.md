# Far-field noise from surface data: the pulsating sphere (ADV-31)

`orion pulsating-sphere CASE` writes a sphere of radius 0.1 m in still air (1e5 Pa, 300 K) whose
surface moves in and out at 0.1 m/s and ka = 1 (552.7 Hz). Run `blockMesh` and `rhoPimpleFoam`
in CASE (8 periods, about 2 minutes on one core), then `orion pulsating-sphere CASE --report`
carries the surface data to an observer 100 radii out with ORION's Ffowcs Williams-Hawkings
integral and prints the far-field pressure against the analytic wave. Options: `--ka`,
`--periods`, `--observer` (radii). Code: `meshing::pulsating_sphere` (case),
`post_processing::fwh` (the integral); real test (opt-in, about 3 minutes):
`crates/meshing/tests/real_adv_31_pulsating_sphere.rs`.

## The case

3D, inviscid and compressible: the six-block cubed-sphere O-grid (8 x 8 cells a face; the wave is
spherically symmetric), 60 radial cells to 8 radii (54 cells a wavelength), then 40 cells growing
to 40 radii so the outgoing wave is damped before it meets the non-reflecting outer boundary
(`waveTransmissive`). Second-order `backward` time and `linear` space, 100 steps a period. The
surface motion is a transpiration velocity on the fixed sphere (`surfaceNormalFixedValue` with a
`sine` ramp); at Mach 3e-4 that is acoustically the same as moving the wall. OpenFOAM's `surfaces`
function object writes `p`, `U` and `rho` on the sphere every step (`raw` format).

The analytic wave (Morse and Ingard, Theoretical Acoustics, 1968, section 7.1; Pierce, Acoustics,
1989, section 4-3): `p'(r, t) = rho0 c u_a (a / r) ka / sqrt(1 + (ka)^2) sin(omega (t - (r - a) / c)
+ atan(1 / ka))`.

## The acoustic analogy

`post_processing::fwh` is Farassat's formulation 1A (NASA TM-2007-214853) for a fixed surface
(solid or permeable) and a fixed observer in air at rest: thickness `Q = rho u_n` and loading
`L_i = (p - p0) n_i + rho u_i u_n`, each panel's terms taken at its emission time, time
derivatives by central differences. The quadrupole volume term is left out (zero when the surface
holds all the nonlinear flow). Panel areas and normals come from the case mesh's wall patch; the
surface files must be in the patch's face order (`interpolate false`, `triangulate false`). The
first 3 periods are left out (start-up) and the amplitude is a least-squares sine fit. On exact
analytic surface data the integral reproduces the far field within 1 percent and 0.03 rad (unit
test `adv_31_monopole_surface_gives_the_exact_far_field`).

The requirement asks for "an open-source acoustic analogy tool". OpenFOAM v2406 has none built in
and the add-on libraries (libAcoustics) are not kept up for v2406, so the tool is ORION's own
(MIT, in the source), working on OpenFOAM's sampled surface output. See traceability 7.4.

## Measured on OpenFOAM v2406 (ADV-31 Passing)

| Quantity | Result |
|---|---|
| Far-field amplitude at 10 m (100 radii) | 0.28646 Pa against 0.28508 Pa: +0.48 % (limit 5) |
| Far-field phase | -0.0019 rad |
| CFD surface pressure amplitude | -1.47 % against the analytic surface pressure |

The far field agrees better than the surface pressure because the thickness term, set by the
prescribed surface velocity, is exact and carries about half the far-field pressure at ka = 1.
