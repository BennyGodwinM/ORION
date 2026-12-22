# Fan curve (ADV-24)

## `orion fan-curve CASE... [--reference fan-01] [--out DIR]`

Each CASE is one solved flow rate of a sweep. For every case it prints the volume flow (the flux
through the inlet patch) and three pressure rises between the inlet and outlet patches: total
pressure `(p + rho V^2 / 2)` out minus in, static, and total-to-static (static out minus total in,
which an inlet-chamber test to ISO 5801 measures for a fan blowing to the open air). `p` is the area
average the `surfaceAverage_<patch>` function object writes (Case Setup writes it for every inlet and
outlet); `--density` (default 1.2) turns an incompressible solver's kinematic pressure into Pa;
`--inlet` and `--outlet` name the patches. It writes `fan-curve.csv` and `fan-curve.svg` (the
curve, with the published one dashed when a reference is given) into `--out` (default: the first
case's parent folder).

`--reference fan-01` compares the total-to-static rise with the measured curve of the benchmark fan
FAN-01 at each computed flow inside the measured range and prints the deviation and the largest
one. `--reference FILE.csv` does the same with your own curve (rows of flow, rise; `#` lines are
comments). Code: `run_control::fan_curve`.

Published reference: Benchmark-Dataset FAN-01, a low-pressure axial fan in a short duct (9 blades,
NACA 4510, 495 mm, 1486 rpm, ISO 5801), European Acoustics Association benchmark platform, Zenodo
https://doi.org/10.5281/zenodo.8418341, licence CC BY 4.0; arXiv:2211.12014. 20 points from 0.20 to
2.08 m3/s (252.8 Pa to 6.8 Pa); the design point reads 126.5 Pa at 1.4 m3/s. The same dataset has the
fan's CAD (`cad_model.igs`, the whole test rig, 3864 surfaces).

## Duct case for a flow sweep

`orion multi-rotor CASE --rpm 1500 --inflow 3 --duct-iterations 400` writes one pitched rotor in a
duct (walls on the four sides, 1.25 radii of room, steady `simpleFoam` with a rotating zone). One
case per inlet speed gives one point per flow (flow = speed x duct area).

## Real check

Opt-in, 3 minutes: `crates/app/tests/real_adv_24_fan_curve.rs`, OpenFOAM v2406, 38k cells per
case, 5 flow rates (0 to 6 m/s at the inlet, 0 to 1.5 m3/s). The flow read back equals the flow set
(1 percent), and the total pressure rise falls as the flow rises (4.06 Pa at no flow to -8.2 Pa at 1.5
m3/s; the duct walls' friction takes it below zero), the shape of a fan's curve. The plot was
rendered and looked at.

## Not done

The row's check, "for a reference fan the curve matches the published data within 5 percent", is
not met. The duct rotor above is a small flat-blade test rotor, not FAN-01, so its curve is far
from the published one (the tool prints this: -100 to -126 percent). Computing FAN-01 itself needs
its blades and hub cut out of the rig CAD, a periodic one-blade-passage mesh with the 2.5 mm tip
clearance resolved, and several hours of solver time per flow rate: not done.
