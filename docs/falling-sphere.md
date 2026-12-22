# Falling sphere (ADV-25)

`orion falling-sphere CASE` writes a light sphere (0.1 mm, 120 kg/m3, terminal Reynolds number
0.23) falling from rest in still air: an axisymmetric 5 degree wedge, laminar `pimpleFoam`
(6 400 cells) with OpenFOAM's `sixDoFRigidBodyMotion`. The motion comes from the pressure and
viscous forces on the sphere and its weight; the mesh moves with it. A `line` constraint holds it
on the axis and an `orientation` constraint stops it turning. Run `blockMesh` and `pimpleFoam`
(about 8 minutes), then `orion falling-sphere CASE --report`. Options `--diameter`, `--density`.
Code: `meshing::falling_sphere`; real test (opt-in):
`crates/meshing/tests/real_adv_25_falling_sphere.rs`.

The fall is along +x. The pressure is the dynamic one, so buoyancy is not in the forces: the weight
given to the motion solver is the net weight, `g (1 - rho/rho_s)`, and the sphere's mass is the
wedge's share of it. The forces are in newtons only when `rhoInf` is the air density (the solver
works with kinematic pressure).

The terminal speed (the mean over the last tenth of the run) is compared with the drag balance
`(rho_s - rho) V g = 1/2 rho Cd A v^2`, with Schiller-Naumann `Cd = 24/Re (1 + 0.15 Re^0.687)`;
Oseen's `24/Re (1 + 3 Re/16)` is printed too. Schiller-Naumann was named before the run.

## Measured on OpenFOAM v2406

Terminal speed 0.03426 m/s against 0.03412 (Schiller-Naumann, +0.41 percent, limit 3) and 0.03448
(Oseen, -0.65 percent). The sphere fell 13.8 diameters in 12 relaxation times, and its remaining
acceleration was 0.14 percent of gravity. The domain is 500 radii, whose wall slows the sphere by
about 0.5 percent.

FINDINGS. (1) With `rhoInf 1` the forces were 1/1.2 of what the mass needed, and the sphere settled
at 0.043 m/s, above the Stokes limit; it must be the air density. (2) With three outer correctors
and no relaxation the flow solution blew up in the wake near the axis after about 25 steps, with the
mesh static as well, so it is the solver setting and not the motion coupling; one outer corrector
and three pressure correctors is stable.

## Prescribed motion

`orion falling-sphere CASE --prescribed-speed 0.034` writes the same wedge with a PRESCRIBED
motion: the whole mesh (sphere and domain) translates along the axis at the given speed by
OpenFOAM's `solidBody` motion solver with `linearMotion`, the air is at rest far away (`farField`
holds the lab-frame velocity 0), the sphere starts at that speed at once, and a `forces` function
object measures the drag on it. Run `blockMesh` and `pimpleFoam` (about 40 seconds, 600 steps), then
`orion falling-sphere CASE --prescribed-speed 0.034 --report`. Code: `write_prescribed`,
`prescribed_report`; real test (opt-in, same file as the free-motion test).

The steady drag on a body moving through still air equals the drag in a uniform stream
(Galilean invariance), so it is compared with `1/2 rho Cd A v^2` with Schiller-Naumann's `Cd` and
Oseen's. The path is checked from the mesh points the run writes: the lowest x of all points at the
last time against the first, minus `speed * time`.

Measured on OpenFOAM v2406 at 0.034 m/s (Reynolds number 0.227): drag 6.0735e-10 N, `Cd` 111.49
against 111.61 for Schiller-Naumann (-0.11 percent, limit 3) and 110.38 for Oseen (+1.00 percent);
drag change over the last tenth of the run 0.20 percent; the mesh was 1.2e-11 m (1.2e-7 diameters)
from the prescribed path. This makes the free-motion terminal speed (+0.41 percent) and the
prescribed-motion drag agree with the same law.

## Spin-down in 3D (rotation)

`orion falling-sphere CASE --spin` writes a 3D sphere (0.1 mm, 2500 kg/m3) spinning in still air:
nothing drives it, the viscous torque slows it, and `sixDoFRigidBodyMotion` integrates the rotation
of the rigid body and turns the mesh with it (a `point` constraint holds the centre, the rotation is
free). The wedge cannot do this, since a spin about its axis would turn the wedge. The mesh is an
O-grid of six blocks (a cubed sphere, 96 000 cells) between the sphere and a spherical outer
boundary 20 radii away, both projected onto spheres by `blockMesh`, and the mesh near the sphere
turns with it (rigid inside 3 radii, still beyond 10). Run `blockMesh` and `pimpleFoam` (about 25
minutes on one core, 375 steps), then `orion falling-sphere CASE --spin --report`. Code:
`meshing::spinning_sphere`; real test (opt-in): `crates/meshing/tests/real_adv_25_spin.rs`.

At low Reynolds number the torque on a sphere turning at `omega` in fluid at rest is Stokes's
`8 pi mu a^3 omega`, so with the solid sphere's inertia `2/5 m a^2` the spin decays as
`omega0 exp(-t / tau)`, `tau = (rho_s / rho) a^2 / (15 nu)`; the outer sphere's wall makes it
`(1 - (a/b)^3)` of that. Here `tau` is 23.1 ms, 140 times the viscous diffusion time `a^2 / nu`, so the
torque is quasi-steady. The report fits `ln(omega)` against time over the whole run and compares
the decay time with Stokes's.

Measured on OpenFOAM v2406 (spin 21.6 rad/s at the start, Reynolds number 0.0036, the sphere turns
through 0.46 radians in the run): decay time 23.19 ms against 23.145 ms, +0.19 percent (limit 3);
the spin fell to 0.0829 of its start, Stokes's 0.0826; the centre did not move.

FINDING: the first run started the spin at twice that (one radian turned in the decay time, 0.83
radians by the time it failed) and was within 1 percent of Stokes's decay until 1.6 decay times,
then a period-two oscillation grew in the Courant number and the run blew up at 1.8 decay times. The
run at half the spin, with everything else as it was, ran the full 2.5 decay times without it, so
it comes from how far the mesh has turned (the shear in the blended ring between 3 and 10 radii),
not from the time. The case therefore refuses a turn above 0.6 radians. This is a limit of the
mesh motion for a turning body, not of the torque.

## Not done

A prescribed rotation (a spin held at a set rate: the torque on it would be `8 pi mu a^3 omega`,
checked through the spin-down's torque instead), the sphere's lift in a shear flow, a GUI, a
heavier or larger sphere (higher Reynolds numbers are not run), and OpenFOAM 11.
