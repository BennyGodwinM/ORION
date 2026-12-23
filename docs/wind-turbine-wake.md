# Wind turbine wake against wind-tunnel data (ADV-20)

`orion actuator-disk CASE --wind-tunnel` writes the NTNU model wind turbine as an actuator disk in
its wind tunnel; the same command with `--report` (after `blockMesh`, `simpleFoam` and
`postProcess -func writeCellCentres -latestTime`) compares the wake 6 rotor diameters behind it with
the laser measurements. `--refine N` multiplies the radial and downstream cell counts for a mesh
check. Code: `meshing::wind_tunnel_wake` on top of `meshing::actuator_disk` (see
`docs/actuator-disk.md`); real test (opt-in, 3 minutes): `crates/meshing/tests/real_adv_20_wind_tunnel_wake.rs`.

## The reference

Schottler, J., Bartl, J. and Mühle, F., "Wind tunnel experiments on wind turbine wakes in yaw"
(Zenodo, 10.5281/zenodo.1193656, licence **CC BY-NC 4.0**, so the data are not copied into the
repository: the nine band means in `MEASURED_PROFILE` and the disk mean are derived numbers, with
this citation). A three-bladed model turbine of 0.894 m diameter in the NTNU closed-return tunnel
(2.71 m wide, about 1.82 m high, 13 percent blockage), tip speed ratio 6, measured thrust coefficient
0.87 (tower and support thrust removed), free stream 10 m/s. The case used here is the no-grid
inflow (turbulence 0.23 percent) at zero yaw. A two-component laser Doppler anemometer recorded the
mean streamwise velocity on a 90 mm grid (y within 720 mm, z within 900 mm of the hub), 6 diameters
behind the rotor. The disk mean over the 69 points with `r < 447 mm` is `u/U = 0.6813` (deficit
31.9 percent); the point at the hub is 0.6005.

Deviations from the requirement's text, for Benny to review:

* The data set has the no-grid inflow at 6 diameters only, not 5 (the uniform and shear grids have
  3 and 6). The comparison is at 6.
* "Wake velocity deficit error" is not defined further. The metric was fixed before the first run:
  the area mean of the streamwise velocity over the rotor disk at 6 diameters; error = simulated
  deficit over measured deficit minus one; limit 15 percent (`TOLERANCE_PERCENT`).
* The tunnel is a rectangle, the case is an axisymmetric wedge: its outer slip wall has the radius
  of a circle whose area gives the 13 percent blockage (1.24 m).

## The case

`actuationDiskSource` (Froude) with `Ct` 0.87 in a 5 degree wedge, `simpleFoam`, `kOmegaSST` with
0.23 percent turbulence and a viscosity ratio of 10 at the inlet, 4 radii of flow ahead of the rotor
(the tunnel has 1.79 m), 20 radii behind it, 13 000 cells, 3000 iterations (residuals under 1e-9).

## Measured on OpenFOAM v2406

Mean `u/U` over the rotor disk at 6 diameters: 0.5897 against 0.6813 measured, deficit 0.410 against
0.319, **+28.7 percent: not within the 15 percent limit** (error over tolerance 1.92). On 45 840
cells (radial and downstream counts doubled): 0.5791, deficit 0.421, +32.1 percent, so the
mesh is not the cause. By radius (simulated against measured): hub 0.559 against 0.601; 270 mm
0.559 against 0.666; 450 mm 0.738 against 0.815; 540 mm 0.943 against 0.894; 630 mm 1.082 against
0.967; 720 mm 1.082 against 1.018.

FINDINGS. (1) The disk wake keeps a flat core out to 360 mm and is narrower than the measured one
(the flow beside it, at 630 and 720 mm, is 8 percent above the tunnel speed where the measured one is 3 percent below and 2 percent above): a
disk has no blades, tip vortices, swirl, nacelle or tower, and the mixing that spreads a real wake is
missing. (2) Turbulence in the inlet does not close the gap: with 2, 5 and 10 percent the deficit is
0.375, 0.376 and 0.377 (+17.6, +18.0, +18.2 percent). It is a limit of the model, not of the inflow.
(3) With the uniform grid (10 percent turbulence) the measured disk mean is 0.7360 (deficit 26.4
percent); the disk gives 0.623, +43 percent. ADV-20 therefore stays In progress.

## The blade-element rotor (part 6): ADV-20 not met once the mesh is fine enough

`orion actuator-disk CASE --wind-tunnel --blade-element` writes the same turbine as blade
elements in the tunnel's own box (`meshing::wind_tunnel_rotor`; options `--cell-size`, `--pitch`).
Run `blockMesh`, `topoSet`, then `simpleFoam` (serial, or `decomposePar` and `mpirun`), then
`reconstructPar -latestTime -fields '(U)'`, `postProcess -func writeCellCentres -latestTime` and
`orion actuator-disk CASE --wind-tunnel --blade-element --report`.

What changed from the disk and why: the disk's mass deficit in the wake was right (0.263 against
the measured 0.251, integrated over the wake) but the wake was too narrow and too deep. The
loading was uniform and had no swirl, no root or tip structure. So the rotor is now OpenFOAM's
`rotorDisk` source with the blade of the data set (chord and twist of table 8 of its
documentation: `BLADE`) and the lift and drag of the NREL S826 at Reynolds number 90 000 (`POLAR`,
computed with NeuralFoil, a network trained on XFOIL results; XFOIL itself crashes in this
container). The domain is the real 2.71 m wide, 1.8 m high box (slip walls, 1.788 m ahead of the
rotor, 7.5 m behind it, 36 mm cells around the rotor and wake, 618 000 cells), `kOmegaSST` at the
tunnel's 0.23 percent turbulence. Nothing is tuned to the wake: the collective pitch is trimmed so
the rotor's thrust equals the measured one (`Ct` 0.87, 27.31 m4/s2 over density), which is the
input the disk gets too; the pitch that does it is 4.6 to 5.1 degrees (the `targetCoeffTrim`
model).

Result at the default 36 mm cells (OpenFOAM v2406, 2500 iterations on two cores, 2 to 4 s per iteration):

| Iteration | Mean u/U over the rotor disk, 6 diameters | Deficit | Error against the measured deficit 0.3187 |
| --- | --- | --- | --- |
| 1100 | 0.6622 | 0.3378 | +6.0 percent |
| 1600 | 0.6580 | 0.3420 | +7.3 percent |
| 2500 | 0.6595 | 0.3405 | **+6.9 percent** (limit 15, error over tolerance 0.46) |

By radius at 2500 (simulated against measured): 0 mm 0.496 against 0.601; 180 mm 0.559 against
0.629; 360 mm 0.710 against 0.729; 450 mm 0.807 against 0.815; 540 mm 0.915 against 0.894;
630 mm 1.025 against 0.967; 720 mm 1.074 against 1.018. The disk's +28.7 percent became +6.9.

### The error grows as the mesh is refined: not met

The same case on four meshes (the thrust is trimmed to the measured one each time; 2500
iterations; the mean over the disk at 6 diameters):

| Cells around the rotor and wake | Cells | Mean u/U | Error against the measured deficit |
| --- | --- | --- | --- |
| 45 mm | 350 000 | 0.6691 | +3.8 percent |
| 36 mm | 618 000 | 0.6595 | +6.9 percent |
| 30 mm | 960 000 | 0.6428 | +12.1 percent |
| 25 mm | 1 616 000 | 0.6322 | **+15.4 percent** (limit 15, error over tolerance 1.03) |

The wake gets deeper as numerical diffusion falls. The steps (3.1, 5.2, 3.3 points) have not
settled, and the error only grows with refinement, so a mesh-independent value below 15 percent
is not in sight: the finest mesh is already over the limit.
The coarse meshes meet the requirement only because their numerical diffusion fills the wake in.
So **ADV-20 is not met** and the 15 percent limit was not loosened. The profile shows what is
missing: at the finest mesh the wake centre is 0.454 against 0.601 measured (too deep), and outside
the wake the flow is 6 to 8 percent too fast (1.079 against 1.018 at 720 mm), as if the real wake
mixed more and the bypass flow slowed more than `kOmegaSST` allows. The hub, nacelle and tower
(not modelled), the tunnel wall boundary layers (slip walls here) and the blade-tip vortex
breakdown are the candidates; none was tested.

## Source gotchas (rotor source)

* The source is a propeller model: positive lift is a force on the blade along the axis, and the
  angle of attack is the chord angle minus a flow angle measured for a flow against the axis. A
  turbine (the force on the blade is downstream) is modelled with the axis pointing downstream,
  negative `rpm` and every chord angle (twist and collective) with its sign reversed; the angle of
  attack then comes out as the turbine's own. The first run with the propeller sign convention
  gave a jet 1.3 times the tunnel speed behind the rotor.
* The blade table is `(radius twist chord)`, not chord first.
* The trim model is `targetCoeffTrim` (dictionary `targetCoeffTrimCoeffs`, `useCoeffs false` in
  `target`); start it near the answer (a start of 0 degrees blew it up).
* A cell centre on the axis divides by a radius of zero (forces of 1e16): use an even number of
  cells across the rotor.
* The reader of the case needs ascii output (`writeFormat ascii`).

## Licence

The wake measurements are CC BY-NC 4.0 and are not in the repository: `MEASURED_PROFILE` and the
disk mean are derived numbers with the citation. The blade chord and twist table is also from that
data set's documentation (a dimension table of a published turbine design; Krogstad and Eriksen
describe the same blade), kept as numbers with the citation, which is the same cautious choice.
Benny: if you read "non-commercial only" as ruling out even these numbers in an MIT repository,
remove `BLADE` and the profile and the blade-element case stands on a user-supplied table.

## Not done

The actuator line with blade-element forces (the wake of real blades: `docs/actuator-line.md` has
the straight lifting line only), the 3 diameter plane (uniform and shear grid data), yawed rotors,
the shear inflow, a GUI, OpenFOAM 11.
