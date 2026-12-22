# Supersonic inlet analysis and the reference ramp inlet (ADV-10)

## `orion inlet-analysis CASE` (the tool)

Reads a solved compressible case (after `postProcess -func writeCellCentres -func writeCellVolumes
-latestTime`) at a plane the user sets and prints the total pressure recovery, the distortion and
the mass flow ratio:

```
orion inlet-analysis CASE --axis x --position 0.13 --cut-axis y --range 0.0275,0.0415 \
    --pressure 101325 --temperature 300 --mach 3 --capture-area 2.5e-5
```

The plane is the layer of cells across `--axis` nearest `--position`, cut to `--range` along
`--cut-axis` (the inlet's face: from a ramp surface to the cowl lip). Each cell gives a face area
`V / w` (`w` is the layer's width) and the state of its centre. A cell's total pressure is the
isentropic one from its static pressure, temperature and speed, `p0 = p (1 + 0.2 M^2)^3.5`.
Recovery is the mass-weighted `p0` over the free stream's (the area-weighted value is printed
too); distortion is `(p0 max - p0 min) / p0 mean` over the plane; the mass flow ratio is the mass
flow through the plane over the free stream's through the capture area (`--capture-area`, m2,
including the case's depth). Cells with flow against the plane are counted and left out of the mass
weights (a warning on stderr). Code: `post_processing::inlet_analysis`; the plane works on
axis-aligned layers of cells (a blockMesh grid); the gas is air, gamma 1.4.

## `orion ramp-inlet CASE` (the reference case)

A planar two-ramp external compression inlet, inviscid `rhoCentralFoam` (Kurganov, vanLeer): a flat
lead-in (0.02 m), a first ramp that turns the flow by 10 degrees (0.08 m), a second that turns it
14 degrees more (0.03 m) and a 0.01 m run-out, at Mach 3, 101 325 Pa, 300 K; cells 0.4 mm (70 000).
Run `blockMesh` and `rhoCentralFoam` (about 6 minutes on a shared core), `postProcess` as above,
then `orion ramp-inlet CASE --report`. Options `--mach --turn1 --turn2 --cell`. Code:
`meshing::ramp_inlet`; real test (opt-in): `crates/meshing/tests/real_adv_10_ramp_inlet.rs`.

The inlet face is the plane at the second ramp's end, from the ramp's surface to 80 percent of the
way to the second shock (the cowl lip sits there in a shock-on-lip design). The reference is the
published oblique shock relations (NACA Report 1135, Ames Research Staff, 1953): the shock angle
from the theta-beta-Mach relation, the total pressure ratio across each shock
`[(g+1) Mn^2 / ((g-1) Mn^2 + 2)]^(g/(g-1)) [(g+1) / (2 g Mn^2 - (g-1))]^(1/(g-1))` with `Mn = M
sin(beta)`, and the recovery of the two shocks as their product. The formulas are unit-tested
against the normal-shock table values (M 1.25: 0.9871, 1.5: 0.9298, 2: 0.7209, 3: 0.3283) and the
M 2, 10 degree wedge (beta 39.31 degrees, M2 1.640). For this case: shock angles 27.38 and 35.81
degrees (45.81 from the free stream), Mach 2.505 then 1.921, recovery 0.9631 x 0.9403 = 0.9056.
The mass flow ratio is 1 by construction: the capture height (the free stream's height that
theory sends through the face) comes from the theory's own density, speed and shock angles.

## Measured on OpenFOAM v2406

0.4 mm cells (70 000): recovery 0.9027 against 0.9056 (-0.32 percent, limit 2), mean Mach number
1.919 against 1.921, distortion 1.45 percent, mass flow ratio 0.991, 53 cells in the face. With a
terminal normal shock at Mach 1.921 the ideal inlet's recovery would be 0.686; that is theory only,
printed beside the result.

## What is and is not covered

The reference is the shock relations, not an experimental inlet: no experimental ramp inlet data
set has been chosen (`docs/verification/reference-cases.toml`, `ramp-inlet`). The case has no
cowl, no duct and no terminal normal shock, so the recovery is that of the compression system, and
the viscous losses (boundary layers, shock-boundary-layer interaction) that a real inlet adds are
absent (inviscid, slip wall). The 2 percent limit on a recovery of 0.906 (a 9.4 percent loss) is
a limit of about 20 percent of the loss.
