# Rotor performance and rotor sweep (ADV-18.3, ADV-23)

## `orion rotor-performance CASE` (ADV-18.3)

Prints the six outputs of a rotor from the forces on its blade patches in a solved case: thrust,
torque, power, thrust coefficient, power coefficient and figure of merit (plus advance ratio, the
propeller-convention CT and CP, and efficiency). Needs `<patch>_forces` function objects (Case
Setup writes them). Options: `--patches a,b --radius R --rpm N [--axis x,y,z] [--origin x,y,z]
[--speed V] [--density rho]`. Code: `post_processing::rotor_performance`.

Conventions: `CT = T / (rho A (Omega R)^2)`, `CP = P / (rho A (Omega R)^3)`, `FM = CT^1.5 /
(sqrt 2 CP)` (hover); propeller `CT = T / (rho n^2 D^4)`, `CP = P / (rho n^3 D^5)`, `J = V / (n D)`.
Thrust is along the axis; torque is the fluid's resisting moment about it; the moments are moved
from the forces' `CofR` to the `--origin` on the axis.

Real check (opt-in, 7 s: `crates/post-processing/tests/real_adv_18_rotor.rs`): the v2406 MRF
stirred vessel `mixerVessel2D` at 1000 and 2000 rpm: torque 9.93e-5 and 3.87e-4 N m per unit
density (ratio 3.89 for twice the speed, 4 expected in turbulent flow), CP 3.71e-3 and 3.61e-3 (-2.7 %),
thrust 0. There is no published reference for this tutorial: the propeller thrust and torque
against a published propeller are in `docs/hover-rotor.md`: thrust (ADV-18.1) is met, torque (ADV-18.2) is not.

## `orion rotor-sweep BASE --out DIR` (ADV-23)

Makes one case per value in `DIR/case-NNNN` from a base case with one rotating zone
(`constant/MRFProperties` with one `omega`): `--kind tip-speed-ratio` holds the freestream speed
`--fixed` (m/s) and sets `Omega = lambda V / R`; `--kind advance-ratio` holds the rotation rate
`--fixed` (rpm) and sets `V = J n D` in `0/U`; `--kind rotation-rate` takes the values as rpm (no
stream: a stirrer, a fan). Up to 64 values; 8 values make 8 cases. After the cases have run, the
same command with `--report --patches blade1,blade2` writes `rotor-curve.csv` and the power
coefficient plot `rotor-curve.svg` into DIR. Code: `run_control::rotor_sweep`.

Real check (opt-in, 26 s: `crates/run-control/tests/real_adv_23_rotor_sweep.rs`): the mixer at 8
rotation rates (400 to 2000 rpm): 8 cases, 8 points, CP 3.99e-3 falling to 3.61e-3 (within 8 % of
the mean, as turbulent flow gives). The plot was rendered and looked at. The two ratio kinds are
checked at file level (the ratios, `omega` and the speed written in each case); no real
case with an axial stream was run.

## Not done (rows ADV-18 to ADV-24)

ADV-18.2 torque against published data (thrust: see `docs/hover-rotor.md`); ADV-20 wind turbine wake;
ADV-21 two rotors, each with its own thrust (the performance function takes any patch list, so
each rotor's blade patches give its own numbers; no two-rotor case yet); ADV-22 blade pitch
parameter; ADV-24 fan curve. A GUI for the sweep and the plot.
