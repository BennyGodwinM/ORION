# Hovering rotor against published data (ADV-18)

`orion hover-rotor CASE` writes the Caradonna-Tung model rotor in hover into CASE; the same command
with `--report` prints its thrust, torque, power, coefficients and figure of merit (the ADV-18.3
outputs of `orion rotor-performance`) and the thrust coefficient against the published value.
Options `--collective`, `--rpm`, `--level` (blade surface refinement, default 5), `--layers` (prism
layers on the blades, default 0), `--edge-levels` (extra refinement of the trailing edge, default 0),
`--iterations`, `--first-order`. Code: `meshing::hover_rotor`; real test (opt-in, about 40 minutes on four
cores): `crates/meshing/tests/real_adv_18_hover_rotor.rs`.

## The reference

Caradonna, F. X. and Tung, C. (1981), *Experimental and analytical studies of a model helicopter
rotor in hover*, NASA TM 81232 (NTRS 19820004169, open access). A two-bladed rotor of untwisted,
untapered NACA 0012 blades, radius 1.143 m (45 in, from the report's figure 1), aspect ratio 6
(chord 0.1905 m), half a degree of precone. At 8 degrees collective pitch the report's figure 4
gives the thrust coefficient `CT = T / (rho pi R^2 (Omega R)^2)` at four rotor speeds:

| Rotor speed | Tip Mach number | CT |
| --- | --- | --- |
| 1250 rpm | 0.439 | 0.00459 |
| 1750 rpm | 0.612 | 0.00455 |
| 2250 rpm | 0.794 | 0.00462 |
| 2500 rpm | 0.877 | 0.00473 |

The case runs the first (1250 rpm, tip speed 149.6 m/s) and compares with 0.00459. The report
publishes no torque or power: the blade pressures are measured and integrated for the load, not the
shaft torque. **ADV-18.2 (torque within the published tolerance) therefore has no reference here
and stays open.** The tolerance of the thrust check is 2.5 percent: the report states no
uncertainty, so it is the spread of the four measured values (-1.6 and +2.3 percent about their mean)
rounded up. The choice of this reference and tolerance is flagged for Benny to confirm
(`docs/verification/reference-cases.toml`, `caradonna-tung-hover`); the earlier proposal there, the
UIUC Propeller Data Site (thrust and torque coefficients, 5 percent), stays as the source for the
torque half: its propeller geometry is a table of chord and pitch with no airfoil, which would
make the blade shape an assumption, where Caradonna-Tung's is printed.

## The case

Steady multiple reference frame, `simpleFoam`, `kOmegaSST` with wall functions, incompressible
(the thrust coefficient changes by under 4 percent across the measured tip Mach numbers 0.44 to
0.88, so compressibility is not needed at 0.44), air at 1.2 kg/m3 (CT is dimensionless).
The blades are closed STL surfaces (`blade1`, `blade2`; NACA 0012 with the closed trailing edge,
quarter-chord pitch axis, root at 0.1 R: an ASSUMPTION, the report does not print the cut-out; its
share of the thrust is small). `snappyHexMesh` meshes a 7 x 7 x 7 m box with 0.25 m cells; the blade
surface is refined to level 5 (7.8 mm, 24 cells over the chord), a tube of radius 1.3 R round the
rotor to level 3 and the wake below it to level 2, with feature edges at the leading and trailing
edge; a cylinder of cells (1.3 R radius) is the rotating zone (`MRFProperties`). The far field is a
total pressure boundary with entrainment. No prism layers: the first cell is much thicker than the
boundary layer, so the blade walls use wall functions well outside their range (y+ near 1000).
One `<blade>_forces` function object per blade feeds `orion rotor-performance`.

## Measured on OpenFOAM v2406

The case as ORION writes it (second-order `linearUpwind`, 544 000 cells), 1593 iterations on four
cores (the last 200 changed the thrust by 0.05 percent):

| | ORION | Published |
| --- | --- | --- |
| Thrust | 511.5 N | 506.1 N at CT 0.00459 |
| CT | 0.004639 | 0.00459 (+1.07 percent; limit 2.5 percent, ratio 0.43) |
| Torque | 75.9 N m | not published |
| Power | 9.93 kW | not published |
| CP | 6.02e-4 | not published |
| Figure of merit | 0.371 | not published |

With first-order `upwind` on a 390 000-cell mesh (blade surface 11 mm) CT was 0.004653 (+1.4
percent). The thrust is within the tolerance on both. There was no finer mesh: the next level is
about four million cells.

FINDINGS. (1) The first run (SIMPLEC, `consistent yes`, momentum relaxation 0.9, `linearUpwind`)
blew up within 50 iterations (forces of 1e10 N); `consistent no`, relaxation 0.7 (p 0.3) is
stable from a standing start with second-order momentum too. (2) **The torque is not
trustworthy.** The figure of merit 0.371 is far below what a rotor of this kind reaches (about 0.6
to 0.7): the profile power is overpredicted, the coarse near-wall cells and wall functions at
y+ near 1000 over-estimate the skin friction. A blade-element estimate (induced power with a
factor 1.15 plus a profile drag coefficient of 0.01) gives CP near 3.9e-4 against the 6.0e-4
here. That estimate is not a reference; it says why the torque row stays open and what to fix
first (prism layers with y+ near 30 to 100, or a finer mesh) before judging the torque against a
reference. (3) The thrust is, like a pressure-dominated lift, much less sensitive to the near-wall
treatment than the torque.

## Not done

ADV-18.2 (torque); a propeller with advance ratio (`rotor-sweep` reuses this case's output); a
finer mesh and prism layers; the root cut-out of the real rotor; compressible run at higher tip
Mach numbers (the other three rotor speeds); a GUI.

## Torque: what does not explain it (part 5)

The torque is 2.5 times what a blade-element estimate gives, and the two obvious causes were tested
on the same rotor (OpenFOAM v2406, 1250 rpm, 8 degrees; thrust N / torque N m / figure of merit):

| Mesh | Cells | CT | Thrust | Torque | FM |
| --- | --- | --- | --- | --- | --- |
| Baseline (wall functions on the surface cells, y+ near 1000) | 544 000 | 0.004639 | 511.5 | 75.9 | 0.371 |
| `--layers 6` (first layer 0.4 mm, y+ near 60, 4.6 layers on average, 89 percent of the surface) | 602 000 | 0.00468 | 515.8 | 76.9 | 0.371 |
| `--layers 6 --edge-levels 2` (trailing edge cells 1.95 mm instead of 7.8 mm) | 739 000 | 0.00467 | 515.2 | 75.1 | 0.379 |

So **neither the wall treatment nor the trailing-edge bluntness is the cause**; the torque moves by
1.4 percent and the thrust stays inside the 2.5 percent tolerance (+1.1, +1.9, +1.8 percent).

Where the torque comes from, on the finest mesh: of each blade's 37.5 N m, the pressure part is 31.5 and
the skin friction about 6. The pressure torque by twelfth of the span, summed from the written blade surface
(total -31.5 N m against the forces function object's -32.1): the outer quarter (0.75 to 1.0 R)
carries 73 percent of it and 65 percent of the thrust; the last twelfth alone 9.7 of the 31.5 N m
and 65 of the 259 N of thrust. There the torque per thrust is 0.149 N m/N, where the mean induced
inflow gives 0.055: the blade is strongly tip loaded and the local downwash by the tip vortex is
several times the mean. That is a physical effect in part, and it is the next thing to check: a
finer tip region, the blade tip's shape (a flat cap here), and whether a steady
multiple-reference-frame run holds the tip vortex's strength. The question that decides ADV-18.2
is the reference, not the mesh: the report publishes no torque.

## Torque against measured data: the Althoff rotor (part 6)

Caradonna-Tung publishes no torque, so ADV-18.2 needed another rotor. **Reference chosen:**
Althoff, S. L. (1988), *Effect of advanced rotorcraft airfoil sections on the hover performance of
a small-scale rotor model*, NASA TP-2832 (NTRS 19890014893, open access). Its table IV lists every
measured point of the baseline NACA 0012 rotor: thrust coefficient `CT`, torque coefficient `CQ`
and figure of merit, at three tip speeds. The geometry is printed (figure 3): four blades of radius
32.5 in (0.8255 m), chord 0.097 R out to 0.75 R and then tapering 3 to 1 to 0.032 R, minus 13
degrees of linear twist, NACA 0012 throughout. `orion hover-rotor CASE --althoff` writes it
(`HoverSpec::althoff_baseline`: 2000 rpm, tip speed 173 m/s, Mach 0.512 at the report's 567 ft/s,
the lowest speed and so the one an incompressible solver can answer); `--report` compares `CQ` with
the measured curve at the case's own `CT` (the 35 points of the 567 ft/s column, `ALTHOFF_CT_CQ`,
a local parabola through the points within 0.002 of `CT`). The comparison is at equal thrust
because the report does not list the collective; the collective of the case only sets where on the
curve it lands. **The tolerance, fixed before the first run: 5 percent** (the report's precision is
3e-6 in `CQ`, under 1 percent; the points scatter about 2 percent about a curve; the three tip speeds
differ by up to 3 percent at one `CT`). Assumptions: the blade is modelled from 0.2 R (the report's
root fairing inside 0.25 R is left out), the twist is linear from 0.25 R to the tip and the
collective is the pitch at 0.75 R, the pitch axis is at the quarter chord, air at 1.2 kg/m3.

### Result: NOT met

OpenFOAM v2406, steady MRF `simpleFoam`, `kOmegaSST`, wall functions, the same setup as above with
the blade surface at level 6 (2.8 mm cells, 28 over the chord and 9 at the tip), 975 000 cells, 9
degrees collective, second-order momentum:

| Mesh | CT | CQ | Measured CQ at that CT | Error | FM |
| --- | --- | --- | --- | --- | --- |
| Level 6, 975 000 cells, 1500 iterations | 0.00594 | 7.23e-4 | 4.85e-4 | **+49.0 percent** | 0.447 |
| Level 6 and leading and trailing edges 2 levels finer (0.7 mm), 1.5 million cells, mapped from the first and run 1200 iterations | 0.00603 | 7.13e-4 | 4.95e-4 | **+43.9 percent** | 0.465 |

The measured figure of merit at this thrust is 0.66 to 0.68. Both are far outside the 5 percent
tolerance (error over tolerance 9.8 and 8.8).

This is a failure of the method and not of the reference: a blade-element estimate (induced power
with a factor 1.15 plus a profile drag coefficient of 0.0095) gives `CQ` 4.9e-4 at this thrust,
the measured value. What was tested, with the effect on the torque:

* Wall treatment and trailing edge (part 5, Caradonna-Tung rotor): none.
* Mesh level 6 against the leading edge refined to 0.7 mm (this part, `--edge-levels`; the
  leading edge of a smooth section is not a sharp edge, so `surfaceFeatureExtract` was given the
  leading and trailing edges and the root and tip outlines as a file, `blade_edges_obj`): 5
  points of the 49.
* Energy balance on the level 6 solution: the total pressure flux through a plane 0.6 R below
  the rotor is 6.3 kW (4.7e-4 as a coefficient) of the 9.6 kW shaft power. The wake therefore carries
  1.47 times the ideal induced power (a real rotor 1.15) **and** a further 2.6e-4 (three
  tenths of the power) is lost within the blade's own boundary layer and the near wake, against
  about 1.2e-4 for the profile drag. Both are too large.

Not tried: prism layers with the Althoff blade (they changed the torque by 1 percent on the
Caradonna-Tung rotor), a finer wake mesh (the wake is 22 to 45 mm cells, the tip chord is 26 mm,
so the tip vortex is unresolved), transition (the real boundary layers are laminar over much of
the chord at Reynolds numbers of 0.4 to 0.9 million; `kOmegaSST` is fully turbulent), and a time
accurate sliding mesh run. The next experiment is a wake mesh of 11 mm around the blade tips.
