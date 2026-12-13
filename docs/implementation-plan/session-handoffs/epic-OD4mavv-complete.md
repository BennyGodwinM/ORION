# Epic OD4mavv: Case Setup Wizard — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic OD4mavv` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 5 (undisclosed: 5, waived: 0, fixed at wrapup: 5, amended: 0, pending: 0)

| TOR ID | Unmet | Disclosed | Implementer decision | Verifier finding | Waived by / Date / Reason |
|--------|-------|-----------|----------------------|------------------|---------------------------|
| TOR-03-gpGbgWg | no test rendered the empty state's prompt or selector | **no** | — | FIXED DURING WRAPUP — egui test asserts the exact prompt and a labelled, enabled "Solver family" selector; choosing a family starts the wizard (the silent "Start" button that picked the only family is gone) | — |
| TOR-03-tJKl1WO | test called `try_advance()` and checked a `needs_focus` flag; message render and real focus unchecked | **no** | — | FIXED DURING WRAPUP — test clicks the real "Next", asserts the exact message directly beneath the field and egui focus on the Inlet velocity field | — |
| TOR-03-sQ3UyPe | test never reached Review or checked the Solve button state | **no** | — | FIXED DURING WRAPUP — Solve's enabled state checked through accesskit on Review: disabled (and inert) while an earlier step is invalid, enabled once all valid | — |
| TOR-03-2PuprqL | written case would not run simpleFoam: no k/epsilon/omega solvers or relaxation, missing `div((nuEff*dev2(T(grad(U)))))`, no `0/nut`, no viscosity file, `0/epsilon` reused k's value and dimensions, no `0/omega` for kOmegaSST, zeroGradient on walls, blockMesh `domain` patch missing from every field file; silent defaults for velocity (0.0) and intensity (5 %) | **no** | — | FIXED DURING WRAPUP — `dict_writer::write_case` writes a complete steady incompressible RANS case for v2406 and OpenFOAM 11 (both property-file sets), wall functions, `0/nut`/`0/epsilon`/`0/omega` with correct dimensions; every patch of the real `constant/polyMesh/boundary` seeded (new Freestream role); silent defaults removed; per-file keyword tests for both turbulence models | — |
| TOR-03-uvQrkP0 | Patch Roles step never rendered its error; no-file-written not asserted by the TOR test | **no** | — | FIXED DURING WRAPUP — error renders on the named patch's row with patch and field, focus moves to that row's control; test clicks Next and asserts the case folder is unchanged | — |

## What Was Built

A four-step Case Setup Wizard (Patch Roles → Boundary Conditions → Numerics → Review) that
replaces hand-edited OpenFOAM dictionaries for steady incompressible RANS (simpleFoam). Every
mesh patch from the real `constant/polyMesh/boundary` gets a role (Inlet/Outlet/Wall/Freestream);
missing roles or required inputs block advancing with an inline message and focus on the field.
Scheme and turbulence-model defaults come from a documented fixed table, viscosity and
turbulence length scale are prefilled with visible declared defaults, and Solve — enabled only
when every step validates — writes a complete case for OpenFOAM v2406 and 11.

## Key Files

| File | Purpose |
|------|---------|
| `crates/case-writer/src/dict_writer.rs` | Complete case writer (controlDict entries, fvSchemes, fvSolution, property files, 0/ fields) |
| `crates/case-writer/src/wizard_state.rs` | Validated wizard inputs, declared defaults, patch roles |
| `crates/app/src/screens/case_setup_wizard.rs` | S-03 screen, labelled fields, inline errors, Solve gating |
| `crates/app/src/screens/geometry_workspace.rs` | `chord_meters()` for the length-scale default |
| `crates/meshing/src/case_writer.rs` | `DOMAIN_PATCH_NAME` shared with the wizard |
| `crates/post-processing/src/poly_mesh.rs`, `crates/meshing/src/poly_topology.rs` | Cell-index bounds checks (security review) |

## Key Decisions

- Both OpenFOAM property-file sets are written (v2406: `transportProperties` + `turbulenceProperties`; OF11: `physicalProperties` + `momentumTransport`), documented in the `dict_writer` module table.
- Kinematic viscosity defaults to air at 20 °C (ν = 1.5e-5 m²/s, Çengel & Cimbala Table A-9) and the turbulence length scale to 0.07 × chord (Versteeg & Malalasekera §9.10), both shown in the field with a "Default: …" hint and editable — declared, not silent, at the owner's decision (wrapup). Without a geometry chord the length scale stays empty and required. Inlet velocity and intensity have no default.
- Inflow k, epsilon, omega derive from intensity and length scale with C_mu = 0.09.
- A single `domain` patch is both inflow and outflow via a Freestream role (freestreamVelocity/freestreamPressure); mesh-fixed patch types (empty, symmetry) need no role; a Wall role on a non-wall patch is rejected.
- Design skills used: `frontend-design:frontend-design`.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-03-gpGbgWg | The Case Setup Wizard shall show an empty state offering a solver-family selector until one is chosen | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:862 |
| TOR-03-tJKl1WO | The Case Setup Wizard shall identify a required field left empty, naming the problem and the unit, and move focus to it | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:921 |
| TOR-03-IKDRVS2 | The Case Setup Wizard shall accept a default turbulence model and numerical schemes when the user does not override them | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:1108 |
| TOR-03-sQ3UyPe | The Case Setup Wizard shall keep "Solve" disabled until every required field across every wizard step passes validation | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:960 |
| TOR-03-2PuprqL | The Case Setup Wizard shall write a complete, valid OpenFOAM case from the wizard's entered values with no manual dictionary edit required | `docs/requirements/03-case-setup.feature.md` | PASS | crates/case-writer/src/dict_writer.rs:539 |
| TOR-03-uvQrkP0 | The Case Setup Wizard shall block saving a case whose boundary-condition fields are incomplete, naming the missing patch and field | `docs/requirements/03-case-setup.feature.md` | PASS | crates/app/src/screens/case_setup_wizard.rs:1005 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 6/6 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 5 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 7/7 PASS (Build, Tests, Clippy, Fmt, Run tool, Regression of verified TORs, UX Baseline — fixed at wrapup)
- Tests: 337 passed, 0 skipped, 0 failed

### Highlights
- 🔧 TOR-03-2PuprqL — fixed during wrapup: the written case could not run simpleFoam (missing solvers/schemes/fields, wrong epsilon dimensions, missing `domain` patch); it is now complete for both OpenFOAM versions with per-file keyword tests.
- 🔧 TOR-03-IKDRVS2 — passed as built, then its Given ("set only inlet velocity and turbulence intensity") broke when viscosity and length scale became required; restored by prefilling both with visible declared defaults (owner's choice), with an egui test that enters only velocity and intensity and Solves.
- 🔧 TOR-03-gpGbgWg, TOR-03-tJKl1WO, TOR-03-sQ3UyPe, TOR-03-uvQrkP0 — tests now drive the real screen (clicks, focus, accesskit) and assert the Then's exact texts.
- 🔧 UX Baseline on S-03 (labelled fields, invalid text kept with an inline error, theme error token, write-error banner) fixed during wrapup.
- ❌ The implementer handoff reported 0 deferrals; all 5 gaps were undisclosed.

### Conclusion
Every anchor now has a test that drives the Case Setup Wizard through egui input and asserts the Then's exact text, focus, button state or written files, and source inspection confirms the GUI uses the same code path. All gates pass. Whether simpleFoam runs the written case end to end is the nightly WSL2 validation's job.

### Manual verification performed: No

## Known Issues / Follow-ups

- A real simpleFoam run of the written case is the nightly WSL2 gate; it should also confirm SIMPLE vs PIMPLE settings under OpenFOAM 11 and whether OF11 provides `simpleFoam` (run-control launches it by name).
- snappyHexMeshDict lists region patches without a `regions{}` block, so real snappy patch names may differ from geometry names (the wizard reads the real `boundary` file, so it is unaffected).
- This commit also carries the security-review cell-index bounds checks in `poly_mesh.rs`/`poly_topology.rs` and a race fix in REIorbV's `test_tor_02_ewkxwt8_cancel_offered_after_10s_and_stops_run_within_3s` (waits for the run's stage label before locating Cancel).
