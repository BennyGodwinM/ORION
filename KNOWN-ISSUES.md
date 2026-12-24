# Known issues

Each release has a section here, as `CHANGELOG.md` has its release notes (VER-13). The release
check (`cargo run -p spec-check -- release-docs <version> --release`) refuses to publish a
version that has no section in either file. An entry names the problem and what to do about it.
A release with none writes `- None known.` At a release, the `[Unreleased]` heading becomes the
version, as in `CHANGELOG.md`.

---

## [Unreleased]

### Results
- ADV-18: the hover rotor's torque is 44 to 49 percent above Althoff's measured value (NASA TP-2832) on the meshes tried, so the figure of merit is too low. Thrust is met. Use the rotor torque as a trend, not as a value, until the validation passes.
- ADV-20: the wind turbine wake deficit at 5 diameters is 4 to 15 percent from the Schottler data, and the error grows as the mesh is refined. Treat actuator-disk and blade-element wakes as estimates.
- INT-11: OpenFOAM and SU2 drag on the Mach 2 laminar plate are 5.87 percent apart on the 400 x 200 mesh (limit 5). The comparison on a finer mesh has not finished.
- MSH-17: after Refine from result, the first residual of the new run is not under 10 times the last residual of the old run, because a mapped coarse solution is not a solution on the finer mesh. The run still converges.
- Case Setup's transient wizard case (pimpleFoam, 1 outer corrector) can diverge on the airfoil polar mesh at 18 degrees. Raise the outer correctors or lower the time step.
- rhoCentralFoam on the backward-facing step at 600 m/s can reach negative temperature. Lower the Courant number or use a first-order scheme.

### Cases and import
- An imported case whose `controlDict` names a solver that ORION does not list is run with `simpleFoam` and no message. Check the solver named on the Run screen before you start such a case.
- Tutorials that need `setFields`, `topoSet`, `extrudeMesh` or a mesh copy from another case must have those steps run before import; ORION has no step for them.
- Patches of the motorBike tutorial whose names hold `-`, `:` or `%` get no boundary role. Set their role by hand in Case Setup.

### Platform
- The release has been built and tested by Windows CI and checked on Linux, but not yet accepted on a reference Windows machine: the 1080p and 4K layout, the clean-machine install, a forced Windows shutdown during a solve and the 10-million-cell motorBike are still to be checked (BAS-15, BAS-16, REL-06, UIX-35).
- Without the release signing key, the installer and updates are not signed (VER-16, VER-22). Windows SmartScreen warns on the first start.
- No GPU build exists, so the GPU solver options are never offered (RUN-15).
