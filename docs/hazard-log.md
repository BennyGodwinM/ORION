# Hazard log: result-integrity hazards (MIL-13)

This log follows the hazard analysis of MIL-STD-882E with Change 1 (Task 202, preliminary hazard
analysis, and the software contribution to system risk, section 4.4). A **result-integrity
hazard** is a way that ORION can give a wrong result that looks credible. ORION is a ground
analysis tool; it controls no vehicle. A wrong result becomes harmful only when a person uses it
in a design or clearance decision.

**Status: preliminary.** The severities and likelihoods below are engineering judgement by the
project, not measured rates, and they have not been reviewed by a system safety engineer. An
applicant reviews them against their own system.

## Method

Software control category: 4 (influential: the software gives information that a person uses to
make a safety-related decision, MIL-STD-882E Table IV).

- **Severity** is the worst credible outcome if the wrong result reached a design or clearance
  decision with no independent check (a conservative assumption): I catastrophic, II critical,
  III marginal, IV negligible.
- **Likelihood** is the probability level after the listed mitigations, A frequent, B probable,
  C occasional, D remote, E improbable, F eliminated.
- **SwCI** is the software criticality index from MIL-STD-882E Table V for the control category
  and the severity: for category 4, severity I gives 3, and severity II to IV give 4.
- Each hazard names the requirements that mitigate it. `cargo test -p spec-check` (the
  `hazard_log` test) fails when a hazard has no severity, likelihood or index, when the index does
  not match the matrix, or when a mitigating requirement is not in
  `docs/requirements-specification.md` or has no test in `docs/traceability-table.md`. The status
  of each mitigation (Passing, In progress) is in the traceability table; a hazard whose
  mitigation is not yet Passing is not yet mitigated in fact.

## Hazards

| ID | Hazard | Severity | Likelihood | SwCI | Mitigating requirements |
| --- | --- | --- | --- | --- | --- |
| HAZ-01 | Imported geometry is scaled wrongly (millimetres read as metres), so every load is wrong by a power of ten or a length-dependent factor. | II | D | 4 | GEO-04 |
| HAZ-02 | A force or moment coefficient is made with a wrong reference area, length or moment centre, or the value is not updated after the user changes it. | I | D | 3 | PRJ-09, PHY-20, PHY-26 |
| HAZ-03 | The flow direction is wrong (sign or axis of angle of attack or sideslip), or forces are reported in a different axis system from the one the reader assumes. | I | D | 3 | PHY-16, MIL-09 |
| HAZ-04 | Inputs mix unit systems, or a value is shown with the wrong unit after a change between SI and Imperial. | II | D | 4 | BAS-09 |
| HAZ-05 | A case starts with a missing or defaulted boundary condition, initial value or scheme, and the solver runs on something the user did not choose. | II | D | 4 | PHY-23 |
| HAZ-06 | A failed or diverged run (floating point exception, negative volume, diverging residuals) is shown as a usable result. | II | D | 4 | RUN-12, RUN-13, MON-08 |
| HAZ-07 | A run that has not converged is reported as converged, so a drifting coefficient is quoted as final. | II | C | 4 | NUM-01, NUM-02, MON-08 |
| HAZ-08 | A coefficient is quoted with no estimate of the discretisation error, so a mesh-dependent value looks exact. | I | C | 3 | MSH-39, MSH-37, NUM-09 |
| HAZ-09 | The wall treatment is outside its valid y-plus range in part of the model and the result is shown with no warning. | II | C | 4 | NUM-04 |
| HAZ-10 | A result is used outside the range the code was validated for (for example a Mach number above the validation set) with no notice. | I | C | 3 | FAA-02 |
| HAZ-11 | A result is shown that does not belong to the current inputs, because the case changed after the run or the run cannot be traced to the inputs that made it. | II | D | 4 | PHY-39, PHY-36 |
| HAZ-12 | A defect that is known to change results in the version in use is not shown to the user. | II | D | 4 | FAA-06 |
| HAZ-13 | The same project writes different case files on a rerun, so a witness cannot reproduce a reported result. | III | E | 4 | FAA-05 |
| HAZ-14 | The comparison with measured data is made against the wrong quantity, unit or point, so a poor prediction looks validated. | II | D | 4 | NUM-12, MIL-12 |
| HAZ-15 | The water that reaches the surface (collection efficiency, catch mass) is wrong, so an ice accretion calculation starts from too little or too much water, or parcels that carry less than one droplet are dropped without a message. | II | D | 4 | ADV-32, ADV-33 |

## Reviewing the log

Add a row when a new way to give a wrong result is found, for example from a defect in
`docs/result-affecting-problems.md` (FAA-06), and name the requirement that mitigates it. Do not
raise a likelihood level by editing the table alone: the level follows the status of the
mitigations in the traceability table.
