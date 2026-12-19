# Compressible inlets and outlets (ADV-09)

`case_writer::compressible_bc` gives the OpenFOAM `p`, `U` and `T` entries of a compressible
patch:

| Kind | p | U | T | Use |
| --- | --- | --- | --- | --- |
| Supersonic inlet | fixedValue | fixedValue | fixedValue | all characteristics enter |
| Subsonic inlet | totalPressure | pressureInletOutletVelocity | totalTemperature | one characteristic leaves |
| Supersonic outlet | zeroGradient | zeroGradient | zeroGradient | all characteristics leave |
| Fixed-pressure outlet | fixedValue | zeroGradient | inletOutlet | no waves reach it |
| Non-reflecting outlet | waveTransmissive | waveTransmissive | waveTransmissive | acoustic waves leave |

The non-reflecting outlet advects each field out at `u + c` and relaxes it toward its far-field
value over `lInf` (default: the domain length). Velocity and temperature must be wave-transmissive
too: with `waveTransmissive` on pressure only, v2406 `rhoCentralFoam` reflected 39 percent of a
pulse.

## Pressure pulse check

`case_writer::acoustic_pulse` writes a 1 m tube of still air at 101 325 Pa and 300 K (1000 cells,
inviscid `rhoCentralFoam`, Kurganov flux, van Leer, maxCo 0.1) with a right-running 100 Pa
Gaussian pulse (half-width 0.02 m, simple-wave velocity and isentropic temperature) and a probe at
0.8 m. `orion pulse-case CASE [--outlet non-reflecting|fixed-pressure|supersonic]` writes it;
after `blockMesh` and `rhoCentralFoam`, `orion pulse-case CASE --report` prints the outgoing and
reflected amplitudes.

Real OpenFOAM v2406 (`cargo test -p case-writer --test real_adv_09_pulse -- --ignored`):

| Outlet | outgoing | reflected | reflection |
| --- | --- | --- | --- |
| non-reflecting | 100.03 Pa | 0.104 Pa | 0.10 percent (limit 5) |
| fixed pressure | 100.03 Pa | 102.3 Pa | 102 percent |

Finding: at maxCo 0.2 (the tutorials' value) the explicit scheme let this smooth small pulse
grow by 28 percent in 0.8 ms; maxCo 0.1 keeps it within 0.1 percent.

The forward-step case takes the outlet kind too (`orion forward-step-case --outlet
auto|supersonic|non-reflecting|fixed-pressure`). Below Mach 1 it uses the total-pressure inlet:
on OpenFOAM v2406 at Mach 0.5, fixing p, U and T at the inlet trapped the waves the step sends
upstream (45 times the freestream pressure in the inlet cells), and fixing U and T alone let the
inlet pressure ratchet to 3.3 times. With the total-pressure inlet and the non-reflecting outlet
the step face reaches the total pressure within 1.7 percent.

Not covered: oblique waves (the outlet is one-dimensional), a pulse in the forward-step case, the
GUI.
