# Separated flow and high angle of attack (ADV-15)

On Case Setup > Boundary Conditions, a steady family (simpleFoam, rhoSimpleFoam) at an angle of
attack of **12 degrees or more** (either sign) gets one warning: the flow is likely separated, so
the steady solver may not converge. "Use pimpleFoam instead" (or rhoPimpleFoam) switches to the
time-accurate family. Run & Monitor's transient analysis then gives the lift history's mean, RMS
and spectrum; type an averaging start to leave out the start-up.

The 12 degree limit is a constant chosen to warn early (NACA 0012 stalls near 16 degrees at
Re 6e6). It looks only at the angle typed in Case Setup, not at the geometry's own incidence.

## Real check (OpenFOAM v2406)

NACA 0012, chord 1 m, 30 m/s, 18 degrees, k-omega SST, 4000-cell O-grid from `orion
airfoil-grid`, `pimpleFoam` to 0.6 s (maxCo 0.8, 47 s run): 4289 lift samples, mean Cl 0.748 and
RMS 0.061 from 0.3 s, spectrum peak 17.8 Hz. This shows the option works; the mesh is coarse and
two-dimensional, so the value is not validated.

On the 14 000-cell mesh of `docs/examples/airfoil-polar` (non-orthogonality 80.8, above ORION's
limit of 70) the same transient setup diverged at 0.215 s: the written PIMPLE loop has one outer
and no non-orthogonal corrector.

Code: `WizardState::separated_flow_warning`, `switch_to_transient`. Tests:
`test_adv_15_stalled_airfoil_warns_and_offers_the_transient_solver` (app, egui) and the opt-in
`cargo test -p app --test real_adv_15_stalled_airfoil -- --ignored --nocapture`.
