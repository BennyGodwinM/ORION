# Store separation from a wing pylon on a moving mesh (ADV-26)

`orion store-separation CASE` writes the Eglin wing, pylon and finned store release case, the
generic store-separation test of the US Air Force (Heim, "CFD wing/pylon/finned store mutual
interference wind tunnel experiment", AEDC-TSR-91-P4, 1991). Code: `meshing::store_separation`;
real test (opt-in): `crates/meshing/tests/real_adv_26_store_separation.rs`.

## The case

Full scale (the wind-tunnel model is 1/20 scale):

- wing: 45 degree clipped delta, NACA 64A010, root chord 7.62 m, tip chord 1.016 m, semi-span
  6.604 m, the root on a symmetry plane;
- pylon at mid semi-span (3.302 m), 0.036 m above the store;
- store: 2000 lb (907 kg), 3.018 m long, 0.508 m diameter, tangent-ogive nose, boattail, four
  NACA 0008 fins in an X; centre of gravity 4.65 ft behind the nose; roll inertia 20 and pitch and
  yaw inertia 360 slug ft2;
- flight: Mach 0.95 at 26 000 ft (36.04 kPa, 236.6 K, 293 m/s), no incidence.

The pylon chord (4.4 model inches), its thickness (0.24 in), the store axis depth below the wing
chord plane (1.6 in), the nose and boattail shapes and the fin planform are read off the report's
drawings, so they are approximate.

## The published path

The captive trajectory (CTS) of the store every 0.01 s to 0.33 s, from the Eglin report, as
tabulated in A. K. Dere, "External store separation from fighter aircraft", M.Sc. thesis,
Istanbul Technical University, June 2025, tables 3.3 (centre-of-gravity position in ft from
carriage, aircraft axes X forward, Y outboard, Z down; yaw, pitch and roll in degrees) and 3.4
(velocities and body rates). Both tables are copied into the code as `REFERENCE_POSITION` and
`REFERENCE_RATES`.

## What ORION runs

The ejectors (2400 lbf forward, 9600 lbf aft) push the store for its first 0.33 ft; their forces
read zero from 0.06 s. ORION starts at 0.06 s with the store at its published position and
attitude there, moving with the published velocity and body rates, so the ejector stroke itself
is not simulated.

1. Settling, part 1 (`orion store-separation CASE`): the four surfaces (`constant/triSurface`,
   the store already at its 0.06 s position), `blockMeshDict`, `snappyHexMeshDict`,
   `createPatchDict` (store body and fins become one `store` patch) and an inviscid (Euler)
   `rhoPimpleFoam` case with the store held, local time stepping and first-order upwind schemes.
   Run `blockMesh`, `snappyHexMesh -overwrite`, `createPatch -overwrite`, then `rhoPimpleFoam`
   (or `decomposePar`, `mpirun -np 4 rhoPimpleFoam -parallel` and `reconstructPar -latestTime`).
2. Settling, part 2 (`orion store-separation CASE --release`): switches to second-order limited
   schemes for half as many iterations again. Run `rhoPimpleFoam` again (in parallel:
   `decomposePar -force` first, `reconstructPar -latestTime` after).
3. Release (`orion store-separation CASE --release` again): copies the settled flow into the
   `0.06` folder, writes the store's motion (`sixDoFRigidBodyDisplacement` on the store patch:
   mass, inertia, the published state, gravity) and switches to time-accurate steps on a moving
   mesh (`displacementLaplacian`, diffusivity falling with distance from the store, the pylon and
   the wing). Run `rhoPimpleFoam` again (in parallel: `decomposePar -force` first) to 0.33 s.
4. Report (`orion store-separation CASE --report`): reads the store's state from each written
   time (0.01 s apart; from `processor0` if the run is not reconstructed) and prints computed and
   published position and attitude, and the path check.

Options: `--start-time` (a published time), `--end-time`, `--coarsen N` (every refinement level N
steps coarser, for a quick trial).

## The check (fixed before any run)

The store path is its centre of gravity. At every published time after the release, the
distance between the computed and the published centre of gravity is taken and divided by the
distance the published centre of gravity travels from the release to the last time (3.85 ft
from 0.06 s to 0.33 s). The largest ratio must be at most 10 percent (ADV-26.1). Attitude angles
are printed beside it, not checked. For scale: a store with no aerodynamic force (gravity alone
from the same start) misses by 19 percent on this measure.

## Result (real OpenFOAM v2406)

Fixed before the runs: 10 percent of the published travel. Both runs on 4 cores.

| Mesh | Cells | Largest path miss | Miss at 0.33 s | Run time |
| --- | --- | --- | --- | --- |
| Trial (`--coarsen 1`) | 80 570 | 3.37 percent | 0.130 ft | about 35 minutes |
| Default | 353 893 | 2.68 percent | 0.097 ft | about 3.5 hours |

Gravity alone from the same start misses by 19.4 percent. At 0.33 s on the default mesh the
centre of gravity is at X -0.88, Y -0.23, Z +4.11 ft against the published -0.83, -0.31, +4.14.
The path passes; the attitude does not track as well. Yaw (9.4 against 12.4 degrees) and roll
(5.1 against 6.5) follow the published trend but lag it. Pitch matches to 0.12 s and then turns
nose down: -6.6 against +1.8 degrees at 0.33 s. The pitch history needs the real pylon, fin and
boattail shapes (here read off drawings), and possibly viscous flow, before it can be checked.

## Settings found on v2406

- The settling run diverges from the uniform start with a local Courant number of 1. At 0.3
  with three pressure correctors the trial mesh settles with second-order limited schemes, but
  the full mesh diverges within ten iterations (also with TVD `limitedLinear` schemes); first-order
  upwind from the uniform start, then second-order from that settled flow, works on both.
- `rhoPimpleFoam` on a moving mesh needs `div(meshPhi,p)` in `fvSchemes`.
- The store patch writes its state into `pointDisplacement`; the moving centre is
  `centreOfRotation` (it starts at the centre of mass); `centreOfMass` keeps the starting value.
- Mesh motion stiff only near the store (`quadratic inverseDistance (store)`) folds the cells under
  the pylon by 0.15 s (five inverted faces, non-orthogonality 84 degrees); stiff near the store,
  the pylon and the wing (`inverseDistance (store pylon wing)`) spreads the stretch across the gap.
- Snapped cells at the fin edges are a few millimetres across, so the released run steps at a
  Courant number of 8 (three outer correctors) with steps of at most 1e-4 s.
