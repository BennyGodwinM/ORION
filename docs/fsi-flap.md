# Two-way fluid-structure interaction through preCICE: the flexible flap (ADV-28)

`orion fsi-flap CASE` writes the perpendicular flap that the preCICE project uses to compare its
coupled solvers: a 2D channel 6 m long and 4 m tall, 10 m/s inflow (density 1 kg/m3, kinematic
viscosity 1 m2/s, laminar) and an elastic flap 1 m tall and 0.1 m thick fixed to the floor
(Young's modulus 4e6 Pa, Poisson ratio 0.3, density 3000 kg/m3). The flow bends the flap, which
springs back and swings. Code: `meshing::fsi_flap`; real test (opt-in, about 2 minutes):
`crates/meshing/tests/real_adv_28_fsi_flap.rs`.

ORION writes:

- `precice-config.xml`: forces from the fluid to the solid and displacements back, implicit
  parallel coupling with IQN-ILS acceleration, 0.01 s time windows to 5 s, radial-basis mapping,
  a watch point at the flap tip;
- `fluid/`: OpenFOAM `pimpleFoam` on a moving mesh (`displacementLaplacian`), the flap patch
  coupled by the OpenFOAM-preCICE adapter (`preciceAdapterFunctionObject`, `system/preciceDict`);
- `solid/`: a CalculiX model of the flap (2 x 122 eight-node incompatible-mode bricks, linear
  elastic, direct time integration) for the CalculiX-preCICE adapter (`ccx_preCICE`,
  `config.yml`).

Run `blockMesh` then `pimpleFoam` in `fluid/` and, at the same time, `ccx_preCICE -i flap
-precice-participant Solid` in `solid/`. Then `orion fsi-flap CASE --report` reads the tip's
watch point (`solid/precice-Solid-watchpoint-Flap-Tip.log`) and compares its first swing with the
reference. Option: `--end-time`.

## What to install (in the WSL2 Ubuntu, beside OpenFOAM v2406)

All three are open source; ORION drives them as external programs.

1. preCICE 3 (LGPL-3): the Ubuntu 24.04 package `libprecice3_3.2.0_noble.deb` from the preCICE
   releases, `sudo apt install ./libprecice3_3.2.0_noble.deb`.
2. The OpenFOAM-preCICE adapter (GPL-3) 1.3.1 for OpenFOAM v1812 to v2406: unpack the release,
   source OpenFOAM's `etc/bashrc`, run `./Allwmake` (it builds
   `libpreciceAdapterFunctionObject.so` into the user library folder).
3. The CalculiX-preCICE adapter (GPL-2) 2.20.1 with CalculiX 2.20 sources: `apt install
   libspooles-dev libarpack2-dev libyaml-cpp-dev gfortran libopenmpi-dev`, unpack
   `ccx_2.20.src.tar.bz2` and the adapter, then `make CCX=<ccx>/src
   ADDITIONAL_FFLAGS="-fallow-argument-mismatch -std=legacy"` (gfortran 13 needs those flags) and
   put `bin/ccx_preCICE` on PATH.

## Reference and result (ADV-28 Passing)

The reference is the preCICE project's published result of the same case with OpenFOAM and the
fourth-order deal.II solid solver (preCICE tutorials release v202404.0,
`perpendicular-flap/reference-results/watchpoints`, `openfoam-dealii-v2404.log`): the tip's first,
largest swing is 0.19912 m at 0.75 s. ORION's case uses a different solid solver (CalculiX, linear
bricks), so it is a real comparison. Tolerance 5 percent, fixed before the run.

Measured (OpenFOAM v2406, preCICE 3.2.0, CalculiX 2.20, 501 coupling windows, about 75 s on two
cores): first swing 0.19833 m at 0.74 s, -0.40 percent. The later swings: 0.1834 m at 2.31 s and
0.1748 m at 3.94 s against the reference's 0.1862 m at 2.38 s and 0.1742 m at 4.00 s (-1.5 and
+0.3 percent). The same pair in the preCICE reference (OpenFOAM with CalculiX) gives 0.19833 m,
so ORION's case reproduces the published coupled result.

Limits: the case is the flap only (one geometry, 2D, laminar); the GUI has no FSI screen; ORION
does not start the two participants itself (the commands are above).
