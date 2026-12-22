# Actuator disk (ADV-19)

`orion actuator-disk CASE` writes an actuator disk of radius 1 m in a 10 m/s stream: OpenFOAM's
`actuationDiskSource` (Froude's one-dimensional disk) on a cell zone, an axisymmetric 5 degree
wedge, laminar `simpleFoam` (nu 0.01). The user sets the thrust coefficient `Ct` (`--ct`, above 0
and below 1; default 0.75, so the axial induction is 0.25 and `Cp` 0.5625). Run `blockMesh`,
`simpleFoam` (about a minute), `postProcess -func writeCellCentres -latestTime` and
`postProcess -func writeCellVolumes -latestTime`, then `orion actuator-disk CASE --report`.
Code: `meshing::actuator_disk` (the `fvOptions` entry is `actuation_disk_entry`); real test (opt-in):
`crates/meshing/tests/real_adv_19_actuator_disk.rs`.

The delivered thrust is read from the solution, not from the source term. The outer boundary is a
slip wall, so a momentum balance over the slab between two planes either side of the disk gives
`T = integral (p + u^2) dA` upstream minus the same downstream (per unit density, since the solver
is incompressible). It is compared with the set value `Ct A U^2 / 2`. The mean axial velocity in
the disk cells is compared with momentum theory's `U (1 - a)`.

In a wedge the `diskArea` given to the source is the area of the sector (the full disk's area times
5/360); with the full area the force density would be 72 times too high.

## Measured on OpenFOAM v2406

Set thrust 117.81; balance between planes 0.5, 1, 2 and 4 radii away: 117.39, 117.48, 117.47 and
117.47, so the error is -0.28 percent (limit 2) and the planes agree to 0.1 percent. The velocity
through the disk is 0.961 of momentum theory (7.21 against 7.5 m/s). The source monitors the
incoming velocity at one point 6 radii upstream; its thrust follows that velocity squared, which is
the reason the thrust is within a fraction of a percent but not exact.

FINDING: the first run put the cell zone on every block between the disk's two planes, including
the outer ones, which spread the force over the whole cross-section; the balance still read the
set thrust exactly, and only the unchanged velocity through the disk (1.33 of theory) showed the
mistake. A thrust balance alone does not prove the force acts on the disk.

## Not done

The actuator line model (the requirement asks for both), a GUI control, a 3D case (the disk is a
cell zone of any shape; only the wedge is tested), a disk driven by a table of `Ct` and `Cp`
against speed, and OpenFOAM 11.
