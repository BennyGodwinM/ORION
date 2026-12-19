# Low Mach number guidance (ADV-13)

Case Setup warns when a compressible solver family (rhoSimpleFoam, rhoPimpleFoam) is set up
below Mach 0.3. The Mach number is the inlet speed over the speed of sound at the freestream
temperature (air, Cp 1005 J/(kg K), 28.96586 kg/kmol). The warning appears on the Boundary
Conditions step once the inlet speed and freestream temperature are valid, and offers the
incompressible family with the same time treatment (simpleFoam or pimpleFoam). Clicking
"Use simpleFoam instead" switches the family and the Physics answer; the patch conditions stay,
since every compressible condition is also an incompressible one.

Below Mach 0.3 the density changes by under 5 percent, so an incompressible solver gives the
same flow faster. Keep the compressible family for heat transfer or large temperature changes.

## Preconditioning

- rhoSimpleFoam and rhoPimpleFoam are pressure-based. They stay accurate at low Mach without
  preconditioning, so the warning is about cost, not accuracy.
- rhoCentralFoam (the forward-step case, `orion forward-step-case`) is density-based. OpenFOAM
  has no low-Mach preconditioning for it: below Mach 0.3 its dissipation and its time step
  (set by the acoustic speed) make it inaccurate and slow. Use it for transonic and faster flow.

Code: `case_writer::wizard_state::WizardState::low_mach_warning`, `switch_to_incompressible`,
`LOW_MACH_GUIDANCE`. Tests: `test_adv_13_low_mach_warning_offers_an_incompressible_solver`
(case-writer) and `test_adv_13_mach_0_1_compressible_case_offers_simple_foam` (app, egui).
