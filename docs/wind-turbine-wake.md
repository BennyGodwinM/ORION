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

## Not done

The actuator line with blade-element forces (the wake of real blades: `docs/actuator-line.md` has
the straight lifting line only), the 3 diameter plane (uniform and shear grid data), yawed rotors,
the shear inflow, a GUI, OpenFOAM 11.
