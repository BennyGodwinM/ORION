# Epic OD4mavv: Case Setup Wizard — Implemented

## What Was Built

A four-step Case Setup Wizard (Patch Roles → Boundary Conditions → Numerics → Review) that
replaces hand-edited OpenFOAM dictionaries for the MVP's single solver family (steady
incompressible RANS / simpleFoam). Every imported patch is assigned a boundary-condition role
(Inlet/Outlet/Wall); leaving one unassigned or leaving the inlet velocity empty blocks advancing
and names the exact patch/field with focus moved to it. Scheme and turbulence-model defaults are
pre-filled from a documented, fixed table and used as-is unless the user overrides them. The
Review step's Solve button stays disabled until every step validates, independent of which step
is showing. Clicking Solve writes a complete, solver-ready case (`system/fvSchemes`,
`system/fvSolution`, `constant/turbulenceProperties`, `0/{U,p,k,epsilon}`) with every patch named
in every boundary-condition field file — no manual dictionary edit required.

## Deferrals

Count: 0

None.

## Key Files

| File | Purpose |
|------|---------|
| `crates/case-writer/src/wizard_state.rs` | `SolverFamily`, `PatchRole`, `PatchAssignment`, `SchemeDefaults`, `WizardState`, `FieldError`; `missing_patch_roles`/`validate_boundary_conditions`/`all_errors` |
| `crates/case-writer/src/dict_writer.rs` | `write_case` — validates via `WizardState::all_errors` first, writes only on success |
| `crates/app/src/screens/case_setup_wizard.rs` | `CaseSetupWizard` — Empty/Error/Populated states, 4-step stepper, field-error-and-focus wiring |
| `crates/app/src/screens/mod.rs` | `pub mod case_setup_wizard;` |
| `crates/app/src/gui.rs` | `render_case_setup_wizard`, `CaseSetupWizard` field, tab 2 dispatch |
| `crates/app/Cargo.toml` | `case-writer` path dependency |
| `Cargo.toml` (workspace root) | `crates/case-writer` member |

## Spec Deviations

None.

## Key Decisions

- Boundary conditions are per-patch role assignment (`Inlet`/`Outlet`/`Wall`), not a generic
  per-patch field model — the wireframe's Boundary Conditions step shows only global fields
  (inlet velocity, turbulence intensity); TOR-03-uvQrkP0's per-patch "required field" is
  satisfied by treating the unassigned role itself as that field, not by giving every patch its
  own numeric value.
- `SolverFamily` is an enum with one real variant (`SteadyIncompressibleRans`) offered as a
  selector of one — the wireframe's second family ("Transient incompressible") is wireframe
  content only, with no TOR requiring it to work.
- `SchemeDefaults::default()` is a small, fixed, documented table (`kEpsilon` / `Gauss upwind` /
  `Gauss linear` / `Gauss linear corrected`), not a scheme-recommendation engine computed from
  the mesh/flow regime — TOR-03-IKDRVS2 only requires that *a* declared default gets written.
- No background thread and no Loading state — the Screens table lists only empty/error/populated
  for S-03; writing a handful of small dict files is fast enough to do synchronously, unlike STL
  parsing or a real solver run.
- Case files are written into the same case directory `meshing::case_writer` already
  established (`MeshWorkspace::case_dir`), not a new location; `system/controlDict` and the mesh
  dicts already exist from Epic REIorbV and are not rewritten.
- Design skills used: `frontend-design:frontend-design`.

## TOR Coverage (self-assessment)

| TOR ID | Title | Verdict | Evidence |
|--------|-------|---------|----------|
| TOR-03-gpGbgWg | Empty state shows a prompt and a solver-family selector | PASS | `case_setup_wizard.rs::test_start_seeds_patch_roles_and_enters_populated`; impl `CaseSetupWizard::render_empty_state`/`start` |
| TOR-03-uvQrkP0 | A case with a patch missing a required field names the missing patch and field | PASS | `wizard_state.rs::test_missing_patch_role_is_named`; `case_setup_wizard.rs::test_advancing_with_unassigned_patch_role_names_patch_and_blocks` |
| TOR-03-tJKl1WO | Required boundary-condition field validation with focus on error | PASS | `wizard_state.rs::test_inlet_velocity_required_only_when_inlet_patch_exists`; `case_setup_wizard.rs::test_leaving_inlet_velocity_empty_shows_exact_message_and_moves_focus` |
| TOR-03-IKDRVS2 | Scheme/turbulence-model defaults are applied unless overridden | PASS | `wizard_state.rs::test_scheme_defaults_are_fixed`; `dict_writer.rs::test_solve_without_changing_defaults_writes_declared_defaults` |
| TOR-03-sQ3UyPe | Solve is disabled until every step validates | PASS | `wizard_state.rs::test_all_errors_includes_earlier_step_problem`; `case_setup_wizard.rs::test_solve_disabled_with_earlier_step_invalid_enabled_once_all_valid` |
| TOR-03-2PuprqL | Writes a complete, valid case with no manual edit required | PASS | `dict_writer.rs::test_write_case_for_steady_incompressible_rans_produces_all_required_files`, `test_write_case_rejects_invalid_state_and_writes_nothing` |

## Verification Results (self-assessment)

- **Build:** PASS (`cargo build --workspace`)
- **Clippy:** PASS (`cargo clippy --workspace --all-targets -- -D warnings`)
- **Fmt:** PASS (`cargo fmt --all --check`)
- **Tests:** PASS — 140 tests across the workspace, 0 failed
- **Run tool:** PASS (`cargo run -- --version` → `orion v0.1.0`)
- **Mechanical checks:** every TOR ID greps a hit under `crates/`; the stub/placeholder/todo scan
  over changed/new files found nothing describing incomplete OD4mavv behavior (the same one
  pre-existing, unrelated historical mention of `TOR-01-C1IHBpC` in `docs/design-notes.md`,
  already known from prior epics); `tor-lifecycle sweep` found nothing newly introduced by this
  epic
