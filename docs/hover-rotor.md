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
