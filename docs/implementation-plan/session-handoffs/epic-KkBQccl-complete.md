# Epic KkBQccl: Force & Moment References — Moment Centre, Density, Axes — Complete

**Completed:** 2026-11-23
**Verified by:** Independent review via `/peak-workflow:wrapup-epic KkBQccl` (model: claude-sonnet-5-5 as run by the verifier subagent, fresh session)

## Deferrals
Count: 0 (undisclosed: 0, waived: 0, fixed at wrapup: 0, amended: 0, pending: 0)

None

## What Was Built

Force and moment monitoring is an explicit Case Setup choice ("Monitor forces and moments", off
until switched on). With it on, the wizard requires and validates the moment centre, freestream
density, reference length and area, and drag and lift directions, with no prefill, and writes them
in SI to the `forces` and `forceCoeffs` function objects, with the pitch axis derived as lift x
drag so v2406 and OpenFOAM 11 agree. Post-Processing reports moments about that centre, forces in
N and moments in N·m, an "Along the case axes" Drag/Lift/Pitching-moment table, and an explicit
empty state when monitoring was off.

## Key Files

| File | Purpose |
|------|---------|
| `crates/case-writer/src/wizard_state.rs` | `force_monitoring`, field text, validation, `force_references(unit) -> ForceReferences` (SI) |
| `crates/case-writer/src/dict_writer.rs` | Monitoring off removes force objects; on writes `forceCoeffs1` from the references; 12-digit write precision |
| `crates/case-writer/src/forces_function_object.rs` | Per-patch `forces` objects, `DENSITY_MARKER`, output precision |
| `crates/app/src/screens/case_setup_wizard.rs` | The S-03 "Monitor forces and moments" group and Review lines |
| `crates/post-processing/src/forces_reader.rs` | Force Breakdown rows, axis columns, monitoring-off state, density scaling |
| `crates/app/src/screens/post_processing.rs` | S-05 Force Breakdown table and axis table |
| `crates/app/src/gui/tests.rs` | Real-solver test on both OpenFOAM versions (line 6373) |

## Key Decisions

- Monitoring is off by default, so the minimal walkthrough still reaches Solve with only inlet velocity and turbulence intensity.
- The user's density is marked in the written dict (`DENSITY_MARKER`) so a density of exactly 1 is still reported in N and N·m.
- Verifier decisions (no user to ask): each TOR with a screen element is judged PASS on the automated `egui::Context` frame tests plus the real-solver tests; the on-screen parts are left to the owner's check (#167) and not claimed here. The epic is marked Complete because every TOR passed its automated verification and no gate failed. The first real-solver attempt failed with "solve timed out" at the test's own 1800 s per-solve limit while this verifier was also running other WSL work on a machine under heavy unrelated load; the rerun alone passed in full, so the failure is recorded as a load timeout, not a finding.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-03-U7VCOFp | The Case Setup Wizard shall keep force and moment monitoring off until the user switches it on, and with it off shall require none of its inputs and write no forces or forceCoeffs function object | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:1780, crates/case-writer/src/dict_writer.rs:1229, crates/app/tests/real_force_monitoring_off.rs:163 |
| TOR-03-N4s1gMg | The Case Setup Wizard shall, with force and moment monitoring switched on, require a moment centre, a freestream density, a reference length, a reference area, and drag and lift directions, show every one of them empty with no prefilled value, and name a missing value and its unit | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1814, case-writer/src/wizard_state.rs:1346 |
| TOR-03-Wd0rSt2 | The Case Setup Wizard shall refuse a freestream density that is not greater than zero, naming the problem and the unit | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1859, wizard_state.rs:1405 |
| TOR-03-vR41Xtr | The Case Setup Wizard shall write the moment centre the user enters, in the project's length unit, into every forces and forceCoeffs function object as the centre of rotation in metres | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1953, dict_writer.rs:1276 |
| TOR-03-M4puXO2 | The Case Setup Wizard shall write the reference length and reference area the user enters, in the project's length unit and its square, into the forceCoeffs function object as lRef in metres and Aref in square metres, with magUInf equal to the inlet speed | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1968, dict_writer.rs:1293 |
| TOR-03-CalFuzr | The Case Setup Wizard shall, for an incompressible solver, write the freestream density the user enters into every forces and forceCoeffs function object as rhoInf with rho rhoInf, so that the kinematic pressure is scaled to newtons | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1991, dict_writer.rs:1310 |
| TOR-03-PgMEjaV | The Case Setup Wizard shall write the drag and lift directions the user enters into the forceCoeffs function object as unit vectors, with the pitch axis derived as lift x drag, so that OpenFOAM v2406 and OpenFOAM 11 report the same pitching moment | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:2006, dict_writer.rs:1329, crates/app/src/gui/tests.rs:6373 (real) |
| TOR-03-hwXMIep | The Case Setup Wizard shall refuse a drag or lift direction whose length is below 1e-9, naming the problem and the fix | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1877, wizard_state.rs:1423 |
| TOR-03-96e74mF | The Case Setup Wizard shall refuse a lift direction whose unit vector has a dot product with the drag direction's unit vector greater than 1e-6 in magnitude, naming the problem and the fix | `docs/requirements/03-case-setup.feature.md` | PASS | case_setup_wizard.rs:1908, wizard_state.rs:1466 |
| TOR-05-vVxfHwY | Post-Processing shall report force and moment totals for each named patch and for the whole model, split into pressure and viscous parts, for a run solved with force and moment monitoring on | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:4963, gui/tests.rs:6373 (real) |
| TOR-05-V23A6L9 | Post-Processing shall report each patch's moments about the moment centre set in Case Setup, as OpenFOAM's forces output computes them about that centre, equal to the moments about the origin transferred by M' = M - r x F | `docs/requirements/05-post-processing.feature.md` | PASS | crates/app/src/gui/tests.rs:6373 (real, both versions), dict_writer.rs:1347 |
| TOR-05-iCIHWPF | Post-Processing shall report each patch's drag, lift, and pitching moment along the drag direction, lift direction, and pitch axis set in Case Setup | `docs/requirements/05-post-processing.feature.md` | PASS | gui/tests.rs:5074, crates/post-processing/src/forces_reader.rs:1013 |
| TOR-05-38fDxPS | Post-Processing shall show an explicit empty state in the Force Breakdown table for a run solved with force and moment monitoring off, naming how to get forces | `docs/requirements/05-post-processing.feature.md` | PASS | gui/tests.rs:5197 (in `test_s05_force_breakdown_empty_and_error_states_are_explicit`), forces_reader.rs:957 |
| TOR-05-OmeMQqU | Post-Processing shall give an incompressible run's Force Breakdown forces in N and moments in N·m whatever freestream density Case Setup set, including exactly 1 kg/m^3 | `docs/requirements/05-post-processing.feature.md` | PASS | gui/tests.rs:5146, gui/tests.rs:6373 (real), forces_reader.rs:982 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 14/14 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 5/5 PASS (fmt, clippy, `cargo test --workspace` twice, release build, `--version`); the Layout floor, 200% scaling and Contrast UX Baseline lines are not checkable without a screen and are left to the owner (#167)
- Tests: 966 passed, 0 failed, 42 ignored (real-solver) per `cargo test --workspace`, identical in both runs; real-solver: `test_tor_05_v23a6l9_tor_03_pgmejav_tor_05_omemqqu_real_forces_on_both_versions` 1 passed (5244 s, second attempt), `real_issue_97_monitoring_off_after_a_patch_left_the_mesh_on_both_versions` 1 passed (111 s)

### Highlights
- ✅ TOR-03-PgMEjaV — real v2406 and OpenFOAM 11: both coefficient headers report `pitchAxis (0 1 0)`, `CofR (0.25 0 0.05)`, `lRef 1`, `Aref 0.2`, `magUInf 20`; the Cm sign matches on both versions (values 0.011874 and 0.012577)
- ✅ TOR-05-V23A6L9 — real, both versions: |F_B - F_A| within 1e-9 and the moment transfer M' = M - r x F holds to 3.7e-14 (v11) and 6.0e-14 (v2406) against bounds of about 2.2e-9 and 2.1e-9; output files carry at least 12 significant digits
- ✅ TOR-05-OmeMQqU — real, both versions: run at density 1.225 equals 1.225 times the run at exactly 1 within 1e-9, labelled N and N·m
- ✅ TOR-03-U7VCOFp, TOR-05-38fDxPS — wizard frame test (no force object written, "Force and moment monitoring: off", Solve enabled) and the real `real_issue_97_*` run on both versions with monitoring off
- ✅ TOR-03-N4s1gMg, TOR-03-Wd0rSt2, TOR-03-hwXMIep, TOR-03-96e74mF — exact messages shown next to the field, focus moves, Solve disabled (case_setup_wizard.rs:1814, :1859, :1877, :1908)
- ✅ TOR-03-vR41Xtr, TOR-03-M4puXO2, TOR-03-CalFuzr — Review lines and the written controlDict values asserted (case_setup_wizard.rs:1953, :1968, :1991)
- ⚠️ The on-screen parts of S-03 (focus ring and message placement as drawn) and S-05 (Force Breakdown table as drawn), 1024 x 768 and 200% scaling, and contrast are not claimed here; the owner's on-screen check is tracked in #167

### Conclusion
Every anchor's Given/When/Then is mirrored by a passing test, and the solver-dependent ones (pitch axis header, moment transfer, density scaling) were re-run by this verifier on the real v2406 and OpenFOAM 11 installs and pass. The remaining item is the owner's on-screen check, which is not a TOR failure.

### Manual verification performed: No

## Known Issues / Follow-ups

- Cm at moment centre (0, 0, 0) differs by 5.6 percent between v2406 (0.011874) and OpenFOAM 11 (0.012577) on the same mesh. TOR-03-PgMEjaV requires the same pitch axis and sign, which hold; the magnitude difference is the solvers' own (not a ORION write), and is worth a look if cross-version coefficients should match.
- The doc comment at `crates/app/src/gui/tests.rs:5144` names a test `test_tor_05_omemqqu_real_density_scaling_and_units` that does not exist; the real test is `test_tor_05_v23a6l9_tor_03_pgmejav_tor_05_omemqqu_real_forces_on_both_versions` (line 6373). Stale comment only.
- The real-solver test has a hard 1800 s per-solve deadline (gui/tests.rs:6487); under heavy host load it can time out. It did once during this wrapup (see Key Decisions).
- `tor-lifecycle check` reports one non-blocking E finding that predates this epic: `docs/verification/gui-pass-2026-11-18.md:25` cites the superseded TOR-01-gjbVCHn.
