# Pipe flow template (ADV-36)

`orion pipe-case <case> --diameter <m> --length <m> (--flow-rate <m3/s> | --pressure-drop <Pa>)
[--fluid water|air | --density <kg/m3> --viscosity <Pa s>] [--roughness <m>]` writes an
axisymmetric (wedge, 5 degrees) `simpleFoam` case of a straight pipe along x and prints what the
Moody chart predicts: the Reynolds number, the regime, the mean velocity, the Darcy friction factor
and the pressure drop over the length. Run `blockMesh` and `simpleFoam` in the folder afterwards.

- Friction factor: `64 / Re` below Re 2300, Colebrook-White from 2300 up (the equation the Moody
  chart plots). Between 2300 and 4000 the flow is transitional: the turbulent value is used and the
  command warns, because no steady calculation predicts it.
- A pressure drop as input gives the mean velocity whose Moody pressure drop over the length it is.
- Fluids: water at 20 degC (998.2 kg/m3, 1.002 mPa s), air at 15 degC and sea level (1.225 kg/m3,
  17.894 uPa s), or a density and viscosity of the user's own.
- Laminar flow: 40 radial cells. Smooth turbulent pipe: k-omega SST resolved down to the wall,
  with a radial mesh whose first cell is 0.5 wall units high (centre at y+ 0.25) growing by 1.07.
  Rough turbulent pipe: standard k-epsilon with wall functions (a rough wall needs them) and a
  radial mesh whose first cell centre is at y+ 40 growing by 1.15; a warning appears when it is
  below 30, which happens for Re below about 30000 in small pipes. 4 axial cells per diameter.
  The inlet velocity is uniform, so the case's pressure drop includes the entrance length
  (`0.06 Re D` laminar, `4.4 Re^(1/6) D` turbulent); `case_writer::pipe::measured_friction_factor`
  fits the pressure gradient over the developed part of a solved case.

## Check on the real solver

`crates/case-writer/tests/real_adv_36_pipe.rs` (opt-in, OpenFOAM v2406, about an hour with other runs on the same 4 cores) writes the case
with ORION's writer, runs `blockMesh` and `simpleFoam`, and compares the measured friction factor
with the Moody value for water in a 50 mm pipe. The limit is the requirement's 3 percent:

| Re | regime | mesh (axial x radial) | measured f | Moody f | error |
| --- | --- | --- | --- | --- | --- |
| 1000 | laminar | 560 x 40 | 0.06409 | 0.06400 | 0.14 percent above |
| 50000 | turbulent | 320 x 77 | 0.02087 | 0.02089 | 0.09 percent below |
| 500000 | turbulent | 320 x 108 | 0.01302 | 0.01316 | 1.06 percent below |

### Why k-omega SST with a resolved wall

The standard k-epsilon model with wall functions gave 2 to 3.4 percent below the chart on every
mesh tried (y+ 15 to 60, radial growth 1.03 to 1.15): 3.2 percent below at Re 50000, 2.3 percent
below at Re 500000, 3.0 percent below at Re 100000. RNG k-epsilon (6.1 percent), realizable
k-epsilon (7.7 percent) and k-omega SST with wall functions (9.7 percent) were further off at
Re 50000.

k-omega SST resolved to the wall was checked on a 0.5 m pipe with a fully developed (mapped)
inlet, for wall cells from 0.1 to 1 wall units high, on real OpenFOAM v2406:

| Re | wall cell height (wall units) | radial cells | f | error |
| --- | --- | --- | --- | --- |
| 50000 | 1.0 | 60 | 0.02034 | 2.6 percent below |
| 50000 | 0.5 | 80 | 0.02083 | 0.3 percent below |
| 50000 | 0.5 | 100 | 0.02085 | 0.2 percent below |
| 50000 | 0.26 | 120 | 0.02120 | 1.5 percent above (not converged) |
| 50000 | 0.1 | 140 | 0.02141 | 2.5 percent above |
| 500000 | 0.81 | 100 | 0.01283 | 2.5 percent below |
| 500000 | 0.49 | 110 | 0.01301 | 1.1 percent below |
| 500000 | 0.24 | 140 | 0.01318 | 0.2 percent above |

The result depends on the wall cell height and does not settle as the cell gets smaller (it
rises through the chart value), so the template's 0.5 wall units is the middle of a range that is
inside 3 percent throughout, not a value tuned to the chart. Spalart-Allmaras on the 0.5 mesh gave
2.5 percent above at Re 50000. On the finest meshes the omega residual stops falling near 2e-3.

Not covered: rough walls on the real solver (they keep k-epsilon with wall functions), pipes
shorter than the entrance length, the transitional range, the 90 degree bend (its O-grid is made
for wall functions, so it keeps k-epsilon).

## Power-law fluids (ADV-38)

`--density <kg/m3> --power-law-consistency <K, Pa s^n> --power-law-index <n>` (no `--fluid`,
`--viscosity`) makes a shear-thinning (n < 1) or shear-thickening (n > 1) fluid of `viscosity = K
shear_rate^(n-1)`. Only laminar flow is supported: the generalised (Metzner-Reed) Reynolds number
`rho U D / (K ((3n+1)/4n)^n (8U/D)^(n-1))` must be below 2300, otherwise the command says so and
writes nothing. The friction factor is `64 / Re` of that number, the pressure drop is
`4 L / D K ((3n+1)/4n)^n (8U/D)^n`, and the analytic velocity profile is
`U (3n+1)/(n+1) (1 - (r/R)^((n+1)/n))` (`case_writer::pipe::PipeSpec::analytic_profile`). The case
uses OpenFOAM's `powerLaw` transport model with the viscosity bounded 10000 times above and below
the wall value, far outside what the flow reaches.

`real_adv_38_power_law_pipe_profile_is_within_2_percent_of_the_analytic_result` (opt-in, OpenFOAM
v2406, 37 s) solves two pipes of 50 mm and 3 m (density 1000 kg/m3) and compares the developed
profile 3 cells before the outlet with the analytic one:

| fluid | Re | worst profile error (of the centreline velocity) | friction factor measured / predicted |
| --- | --- | --- | --- |
| K 0.5, n 0.6, U 0.15 m/s | 48.8 | 0.18 percent | 1.3140 / 1.3127 |
| K 0.05, n 1.4, U 0.5 m/s | 96.1 | 0.16 percent | 0.6666 / 0.6659 |

The fluid library is water and air plus user-defined fluids (Newtonian or power law); no
Herschel-Bulkley, Carreau or Cross model, no turbulent non-Newtonian flow, and the GUI has no
panel for the template yet.

## Mass flow balance, pressure drop and loss coefficient (ADV-37)

`orion flow-balance <case> --density <kg/m3> [--from inlet --to outlet]` reads a solved case: the
volume flux of each open patch is the sum of `phi` over its faces at the latest written time, the
mass flow is that times the density, and the balance error is `|in - out| / max(in, out)` in
percent. With `--from` and `--to` it also prints the static and total pressure drop between two
patches and the loss coefficient `K = (P0_from - P0_to) / (rho V^2 / 2)`, where `V` is the bulk
velocity `Q / A` at `--from` (the dynamic head of both patches uses their bulk velocity, which is a
profile-free estimate: a developed laminar outlet has twice that kinetic energy). The pressures are
the area averages of `p` of the `surfaceAverage_<patch>` function objects, which the pipe case
writes for its inlet and outlet (`post_processing::flow_balance`). A wedge case reports the 5
degree sector it solves, not the whole pipe.

`real_adv_37_pipe_balances_mass_and_gives_the_pressure_drop` (opt-in, OpenFOAM v2406, 60 s):

| case | mass balance error | result |
| --- | --- | --- |
| laminar, Re 1000, 140 diameters | 0.000 percent | static drop 2.063 Pa against `f L / D + 1.28` dynamic heads = 2.060 Pa (0.15 percent; 1.28 is the entrance loss of a uniform inlet, Shah and London 1978) |
| turbulent, Re 50000 | 0.000 percent | static drop 833 Pa, K 1.66 |

## 90 degree bend (ADV-37)

`orion bend-case <case> --diameter <m> --bend-radius <m> --inlet-length <m> --outlet-length <m>
--flow-rate <m3/s> [--fluid water|air]` writes a `blockMesh` case of a 90 degree bend (turning from
+x to +y) with straight pipes before and after it: 15 blocks (a square core of 8 x 8 cells and four
10-cell blocks to the wall, graded to the wall, swept along the pipe in 3 segments, 5 cells per
diameter axially), the pipe template's `simpleFoam` k-epsilon files and the inlet and outlet surface
averages. The bend loss is read as the total pressure drop of the bend case less that of the
straight pipe case of the same centre-line length (`orion pipe-case`, same solver settings), over
the dynamic head of the bulk velocity; the friction of the bend's own length is added back to
compare with a handbook, which includes it.

`real_adv_37_90_degree_bend_loss_coefficient` (opt-in, OpenFOAM v2406, 60 s, 81000 cells) for water
in a 50 mm pipe at Re 100000, centre-line radius 1.5 D, 20 D of pipe before and after:

| quantity | value |
| --- | --- |
| mass balance error | 0.000 percent |
| total pressure drop, bend case / straight pipe | 1959.8 Pa / 1567.5 Pa |
| bend loss beyond the straight pipe | K 0.195 |
| with the friction of the bend's length (f 0.0180, 2.36 D) | K 0.237 |
| handbook (python-fluids `bend_rounded`): Rennels / Miller / Ito | 0.225 / 0.245 / 0.227 |

The CFD value is 5.1, minus 3.2 and 4.4 percent from those, inside the 10 percent of the requirement.
One bend geometry (r/D 1.5) and one Reynolds number were checked; the handbooks differ among
themselves by 9 percent, and the straight pipe the loss is measured against is a uniform inlet that is
not fully developed at 20 D, which is the same in both cases. Not done: other radii, compressible
flow, and the GUI.

## Fully developed inlet (ADV-39)

`--developed-inlet` (the Fully developed inlet box in the app) makes the inlet a mapped condition:
the inlet patch is an OpenFOAM `mappedPatch` that samples the cells 90 percent of the way along the
pipe, `U` copies that section's velocity scaled to the mean velocity (`setAverage`), and `k` and
`epsilon` copy theirs. The converged inlet profile is then the profile the pipe produces itself, with
no entrance length. The pipe must be at least 4 diameters long; bends do not have it.

Real OpenFOAM v2406 (`real_adv_39_developed_inlet_gives_an_exit_profile_equal_to_the_inlet_profile`,
water, 50 mm pipe, 1 m long): the exit profile differs from the inlet profile by 0.001 percent (Re 1000)
and 0.000 percent (Re 50000) of the peak velocity against the 1 percent limit; the laminar profile is the
parabola within 0.16 percent of the centreline velocity and the turbulent centreline is 1.17 times the
mean. With a uniform inlet the same 1 m pipes are still developing at the exit (peak 1.77 times the mean for laminar flow, against the developed 2). `exit_profile_difference` reads the inlet and exit profiles of a solved case.

## A passive scalar (ADV-35)

`orion pipe-case ... --tracer-core F` also adds a passive scalar `tracer`
(`case_writer::passive_scalar`): `0/tracer` is 1 on the inner fraction F of the inlet radius and 0
outside it, `fvSchemes` gets `div(phi,tracer) bounded Gauss upwind`, `fvSolution` a solver, and
`controlDict` an OpenFOAM `scalarTransport` function object (molecular diffusivity 1e-9 m2/s;
turbulent diffusion comes from the turbulence model) that solves it with the flow of `simpleFoam`.
Walls and the wedge faces let no scalar through, the outlet is `inletOutlet`. After the solver has run,
`orion scalar-balance <case>` prints the scalar flow `sum(phi s)` through the inlet and the outlet and
the difference as a percentage of the inflow.

Real OpenFOAM v2406 (`crates/case-writer/tests/real_adv_35_scalar.rs`, water, 50 mm pipe, 1 m long, inner half
released): balance error 0.0004 percent (Re 1000) and 0.0000 percent (Re 50000) against the 0.1 percent limit; the
scalar stays between 0 and 1. Not covered: reacting species, several scalars, scalar sources, and the
graphical interface (the scalar is on the command line only).

## In the app

The Study panel's Pipe flow section does the same without the command line: pick the shape (straight
pipe or 90 degree bend), the fluid and the flow, read the prediction, write the case into a new or empty
folder, run `blockMesh` and `simpleFoam` there, then press Read flow balance on the solved folder. A bend
needs a flow rate and turbulent flow. The folder must be new, empty or an earlier pipe case (it has
`pipe-template.json`); the project's own case is refused.

## Venturi cavitation (ADV-40)

`orion venturi-case <case> [--inlet-diameter m --throat-diameter m --converging-length m
--diverging-length m --inlet-velocity m/s --outlet-pressure Pa]` writes an axisymmetric (5 degree
wedge) `interPhaseChangeFoam` case of a venturi along x: a converging section, a diverging section
and a straight outlet pipe of two inlet diameters (defaults: 50 mm to 25 mm to 50 mm, 0.1 m
sections, 4.5 m/s, 100 kPa absolute at the outlet). Water at 20 degC (998.2 kg/m3, vapour pressure
2339 Pa), its vapour, the Schnerr-Sauer model, laminar flow, no gravity, 20 radial cells and about
2.5 mm axial cells (2420 cells). The command prints the throat velocity, the Bernoulli throat
pressure `p_out + rho (U1^2 - U2^2) / 2` and whether vapour is expected (that pressure below the
vapour pressure). Run `blockMesh` and `interPhaseChangeFoam` in the folder (the run time is three
passes of the inlet velocity through the tube).

`crates/case-writer/tests/real_adv_40_venturi.rs` (opt-in, OpenFOAM v2406, about 110 s for both)
reads the final written time (`case_writer::venturi::cavitation_report`). A cell is a vapour cell
below a water fraction of 0.99 and carries no vapour above 0.999:

| inlet velocity | Bernoulli throat pressure | vapour cells | least water fraction | cells below pSat | below pSat without vapour |
| --- | --- | --- | --- | --- | --- |
| 4.5 m/s | -51 602 Pa (vapour expected) | 45 of 2420 | 0.077 | 27 | 0 (0 at exactly 1) |
| 1.5 m/s | 83 155 Pa (none expected) | 0 | 1.0 | 0 | 0 |

At 4.5 m/s the lowest pressure is 2323 Pa (just under pSat, as the phase change clamps it) and the
vapour lies from 0.139 to 0.277 m, in the diverging section and the start of the outlet pipe, with
the least water at 0.196 m, downstream of the throat at 0.1 m: the laminar flow separates at the
throat corner and the vapour forms in and behind the separated layer. ADV-40.1 is checked at the
final written time only. Not covered: turbulent flow (a laminar solution at this Reynolds number,
about 225 000, is unsteady in nature and axisymmetric here), mesh convergence, other phase change
models, a GUI panel.
