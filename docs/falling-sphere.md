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

## Not done

Prescribed motion, unconstrained rotation (a sphere's lift in a shear flow), a 3D case, a GUI, a
heavier or larger sphere (higher Reynolds numbers are not run), and OpenFOAM 11.
