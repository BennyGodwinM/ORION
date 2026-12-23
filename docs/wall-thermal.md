# Wall thermal condition (ADV-05)

A compressible case (rhoSimpleFoam, rhoPimpleFoam, reactingFoam) has a "Wall thermal condition"
on Case Setup > Boundary Conditions, applied to every Wall patch and recorded in the change
history:

| Choice | `0/T` on a wall |
| --- | --- |
| Adiabatic (default) | `zeroGradient` |
| Isothermal | `fixedValue` at the wall temperature |
| Radiative equilibrium | `externalWallHeatFluxTemperature`, `mode coefficient`, `h 0`, `Ta` = surroundings, `emissivity`, `kappaMethod fluidThermo`, `qr none` |

With `h = 0` the condition keeps only its radiation term, so the wall settles where
`k dT/dn = emissivity sigma (Tw^4 - Ts^4)`. The radiative condition is checked on OpenFOAM
v2406 only; it has not been run on OpenFOAM 11. A buoyant family keeps its own optional wall
temperature instead.

## Hand calculation check (real OpenFOAM v2406)

A still air slab 1 mm thick between a plate at 1000 K and the wall (emissivity 0.8,
surroundings 300 K, nu 1.5e-4 m2/s so k = 0.07495 W/(m K)), 40 cells, `rhoSimpleFoam`, 4000
iterations: wall 780.407 K against 780.404 K from `k (Th - Tw) / L = e sigma (Tw^4 - Ts^4)`
(error below 0.001 percent, limit 2). Pressure must be fixed somewhere: with it floating in the
closed slab the solver did not converge (wall 769.1 K, -1.4 percent, with spurious vertical
velocities), so the test fixes `p` at the plate.

Code: `case_writer::wall_thermal`. Tests: `test_adv_05_wall_types_write_their_t_condition`,
`test_adv_05_wall_thermal_choice_on_the_boundary_conditions_step` (egui) and the opt-in
`cargo test -p case-writer --test real_adv_05_radiative_wall -- --ignored --nocapture`.
