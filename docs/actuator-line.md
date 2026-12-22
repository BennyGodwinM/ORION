# Actuator line (ADV-19)

`orion actuator-line CASE` writes a straight lifting line of body force across a uniform stream
(laminar `simpleFoam`, 342 000 cells, a box 23 m long and 18 by 16 m across, the middle block
refined to 0.1 m cells). Run `blockMesh`, `topoSet` and `simpleFoam` (about 4 minutes), then
`postProcess -func writeCellCentres -latestTime`, then `orion actuator-line CASE --report`.
Option `--lift` (lift over density, m4/s2, default 31.4). Code: `meshing::actuator_line`; real
test (opt-in): `crates/meshing/tests/real_adv_19_actuator_line.rs`. The actuator DISK is in
[actuator-disk.md](actuator-disk.md).

The line lies along `y` at the origin, span 2 m, speed 10 m/s, viscosity 0.01 m2/s (laminar). The
lift is spread over the span as an ellipse and normalised so the 20 columns of source add up to the
set lift exactly. Each column is one `vectorSemiImplicitSource` (`volumeMode absolute`) on a cell
zone of the four cells within 0.1 m of the line, so the force is smeared over 0.2 m along the flow
and 0.2 m across it. A stationary line (a wing) only: a rotating line (a rotor blade) is not made.

## What is checked

Prandtl's lifting-line theory for an elliptic distribution gives a downwash that is the same all
across the span, `w0 = 2 L / (pi rho U s^2)` at the line (0.4997 m/s here) and twice that far
behind it. The smeared source disturbs the cells it sits in, so the downwash is not read there.
A trailing sheet that has not rolled up induces `w(x) + w(-x) = 2 w0` on the centre plane, and the
bound vortex's own flow is antisymmetric in `x`, so the mean of the downwash 0.55 m ahead of and
behind the line, over the middle 80 percent of the span, is the line's `w0`.

## Measured on OpenFOAM v2406

| Sampling distance | Downwash at the line | Against Prandtl 0.4997 m/s |
| --- | --- | --- |
| 0.55 m | 0.5045 m/s | +0.96 percent |
| 0.75 m | 0.4590 m/s | -8.1 percent |
| 0.95 m | 0.4413 m/s | -11.7 percent |

The spread of the value across the middle of the span is 2.2 percent (16 stations): the downwash is
uniform across the span as the theory says. With the viscosity ten times smaller (0.001 m2/s) the
value at 0.55 m is +4.1 percent.

FINDINGS. (1) The value is NOT independent of the sampling distance (table), so the check is
sound only as a statement at one distance. The distance 0.55 m was fixed after looking at the
profile, by the criterion that it lies five and a half cells from the line, outside the smear
(0.1 m) and well inside the distance at which the wake rolls up; the table shows what other
choices give. The row's tolerance (2 percent) belongs to the disk (19.1); the line check here is
"within 5 percent at 0.55 m, uniform across the span within 5 percent". (2) The free wake rolls up:
the downwash on the centre plane 5.45 m behind the line is 0.727 m/s (about 0.73 of the flat-sheet
value 0.994) and not uniform across the span (0.69 at the centre, 0.89 near 0.65 m from it, upwash
outside the vortices). That is physical (the two tip vortices of a rolled-up elliptic wake lie
pi/4 of the span apart and induce about 0.8 of the flat-sheet value at the centre); a comparison
with the flat-sheet `2 w0` far behind the line would have shown a false 27 percent error. (3) The
force on the fluid in the source cells makes their own velocity (about 1 m/s more downward) differ
from the induced one, which is why they are not sampled.

## Not done

A rotating line (rotor blade) with blade-element forces from airfoil tables; a force that follows
the local flow; a GUI.
