# Chemistry and thermal nonequilibrium warning (ADV-02)

ORION's compressible solvers treat air as a perfect gas. Above a limit that assumption fails:
oxygen dissociates, and vibrational and chemical processes take up energy. ORION warns when the
stagnation temperature `T0 = T (1 + (gamma - 1) / 2 M^2)` (total enthalpy `h0 = cp T0`) is above
**2000 K**, about where O2 starts to dissociate at 1 atm (J. D. Anderson, *Hypersonic and
High-Temperature Gas Dynamics*; vibrational excitation starts near 800 K, nitrogen dissociates
from about 4000 K). The warning names the stagnation temperature, the total enthalpy and the
limit.

Where it shows, on Case Setup > Boundary Conditions:

- the Flow condition calculator, which also always shows the stagnation temperature and the limit;
- a compressible case whose inlet speed and freestream temperature are valid. The calculator does
  not repeat the warning then.

Mach 12 at 30 km (226.51 K, 1976 US Standard Atmosphere): T0 = 6750 K, one warning. Mach 2:
408 K, none.

Not covered: the limit is a constant and ignores pressure (dissociation starts later at higher
pressure); incompressible cases warn only in the calculator; command-line case writers do not
warn.

Code: `case_writer::nonequilibrium`, `WizardState::nonequilibrium_warning`. Tests:
`test_adv_02_mach_12_at_30_km_warns_and_mach_2_does_not` (case-writer) and
`test_adv_02_mach_12_at_30_km_shows_one_warning_and_mach_2_none` (app, egui).
