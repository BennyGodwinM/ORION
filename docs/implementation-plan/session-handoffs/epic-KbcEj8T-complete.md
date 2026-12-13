# Epic KbcEj8T: Numerical Trust (Mesh Convergence / GCI) — Complete

**Completed:** 2026-11-18
**Verified by:** Independent review via `/peak-workflow:wrapup-epic KbcEj8T` (model: claude-opus-5-5, fresh session)

## Deferrals
Count: 0 (undisclosed: 0, waived: 0, fixed at wrapup: 0, amended: 0, pending: 0)

None

## What Was Built

On the History & Trust screen (S-06), the user can run a three-mesh convergence study at a chosen refinement ratio (√2 or 2). The study generates two refined meshes from the case's blockMesh background and runs the original plus both refinements through one queue. For each chosen force coefficient it shows the Grid Convergence Index (Celik et al. 2008), a Pass/Fail verdict against the stated tolerance, and an asymptotic-range check. The Credibility Record card always lists all four items (mesh convergence, iterative convergence, code-verification basis, validation basis) and marks a missing one "Not Done". Each cited library reference shows its data source and stated tolerance. "Attach to Report" adds the record to the Post-Processing (S-05) Report Preview and the exported report.

## Key Files

| File | Purpose |
|------|---------|
| `crates/numerical-trust/src/gci.rs` | Richardson extrapolation / GCI (Celik 2008): apparent order by fixed-point iteration, φ_ext, GCI_fine21, GCI_32, asymptotic ratio; named `GciError`s |
| `crates/numerical-trust/src/verdict.rs` | Pass/Fail verdict against a stated tolerance; asymptotic-range check (`ASYMPTOTIC_BAND` ±10 %) |
| `crates/numerical-trust/src/study.rs` | `prepare_study` (refined case copies), `run_study` queue (mesh → solve → read cell count and final force coefficients), `compute_results`, `StudyStore` (`<project>.convergence.json`) |
| `crates/numerical-trust/src/credibility.rs` | Four-item `CredibilityRecord`, `build_record`, `report_lines`, `CredibilityStore` (`<project>.credibility.json`) |
| `crates/numerical-trust/src/reference_library.rs` | Built-in validation reference library; every tolerance traced to a spec acceptance criterion |
| `crates/meshing/src/case_writer.rs` | `rescale_block_mesh_cells` — refines every `hex` block's cell counts by a factor |
| `crates/app/src/screens/convergence_study.rs` | S-06 Mesh Convergence / GCI Study region and "New Convergence Study…" form |
| `crates/app/src/screens/credibility_record.rs` | S-06 Credibility Record card, basis pickers, Attach to Report |
| `crates/app/src/screens/history_trust.rs` | Owns both regions; `scroll_area` (added at wrapup) keeps the S-06 body scrollable |
| `crates/app/src/screens/post_processing.rs`, `crates/post-processing/src/report.rs` | Attached credibility record in the Report Preview and exported report |
| `crates/app/src/gui.rs` | Opens and renders the trust regions inside the S-06 scroll area; moves the attach request into S-05 |

## Key Decisions

- The GCI uses Celik 2008 with h = N^(-1/d). The ratios r21 and r32 come from the measured cell counts (`constant/polyMesh/owner`), not from the requested ratio. Fs = 1.25. App studies use d = 3 (see Known Issues for 2D cases).
- All three runs, including the original, go through one queue and the same solver settings. A GCI is shown only after all three cases succeed. Any failure stops the study with a named reason.
- The asymptotic-range check tests `GCI_32 / (r21^p · GCI_21)` within ±10 % of 1, and the band is displayed next to the result.
- Starting a study writes no change-history entry, because a study is not an edit to the case.
- Fixed during wrapup:
  - The S-06 body renders in a vertical `ScrollArea`.
  - The convergence form returns focus to its "New Convergence Study…" button on close, using the TOR-01-21o2j3S stable-id pattern.
  - `run_study` sleeps 20 ms between solver polls instead of busy-spinning.

## Requirements Implemented

| TOR ID | Title | Feature File | Verdict | Test Reference |
|--------|-------|--------------|---------|----------------|
| TOR-07-NFsnsuB | The History & Trust screen shall generate two additional meshes at a chosen refinement ratio and queue all three runs for a convergence study | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/convergence_study.rs:656 |
| TOR-07-m4G4lEn | The History & Trust screen shall compute a Grid Convergence Index using Richardson extrapolation for the chosen output quantities once all three runs complete | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/convergence_study.rs:709 |
| TOR-07-oj6yD5f | The History & Trust screen shall show a Pass/Fail verdict against a stated tolerance, plus an asymptotic-range check | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/convergence_study.rs:733 |
| TOR-07-96GojK7 | The History & Trust screen shall list all four credibility-record items and mark any missing one as Not Done | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/credibility_record.rs:366 |
| TOR-07-6iiNBJ9 | The History & Trust screen shall attach the credibility record to the exported report when the user clicks Attach to Report | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/credibility_record.rs:458 |
| TOR-07-vX3k9qZ | The credibility record shall name the basis and tolerance for every validation-library reference it cites | `docs/requirements/07-numerical-trust.feature.md` | PASS | crates/app/src/screens/credibility_record.rs:399 |

## Requirement Changes

None

## Verification Summary

### Counts
- TOR Requirements: 6/6 PASS, 0 FAIL, 0 CANNOT VERIFY (0 waived, 0 fixed at wrapup, 0 amended, 0 pending)
- Quality Gates: 6/6 PASS (Build, Tests, Clippy, Fmt, Run `--version`, UX Baseline after 2 fixes during wrapup). N/A: brand compliance, access control, removal gate, deferred-value check, and the nightly WSL2 validation (the §7.1 reference-case gate).
- Tests: 327 passed, 0 skipped, 0 failed

### Highlights
- ✅ **TOR-07-m4G4lEn:** the GCI engine follows Celik 2008. It reproduces the published worked example within 1 % and recovers a manufactured 2:1 solution exactly (p = 2, φ∞ to 1e-9). Tests: `crates/numerical-trust/src/gci.rs:216`, `gci.rs:243`, `crates/app/src/screens/convergence_study.rs:709`.
- ✅ **TOR-07-NFsnsuB:** a √2 study writes 28³ and 40³ blockMesh copies, queues 3 runs, then meshes the 2 new copies and solves all 3 (`crates/numerical-trust/src/study.rs:694`, `crates/app/src/screens/convergence_study.rs:656`).
- ✅ **TOR-07-vX3k9qZ:** every reference-library tolerance traces to a spec acceptance criterion (MSH-39, PHY-20/PST-08, MSH-13, MSH-07, ADV-04). None is invented.
- ✅ **TOR-07-6iiNBJ9:** "Attach to Report" sends the record to the S-05 Report Preview and the exported report (`crates/app/src/screens/credibility_record.rs:458`, `crates/app/src/gui.rs:882`).
- 🔧 **UX Baseline, Layout floor (fixed during wrapup):** S-06 had no scroll area. With about 20 change entries, "Attach to Report" and the credibility card were below a 1024×768 window and could not be reached. The S-06 body now scrolls; regression test with 50 changes.
- 🔧 **UX Baseline, Keyboard & focus (fixed during wrapup):** closing the "New Convergence Study" form left nothing focused. Focus now returns to its button; regression test added.

### Conclusion
All six Given/When/Then statements are met. Each has a test that mirrors the scenario, and source inspection confirms the behavior. The GCI core is checked against both published and manufactured analytical data. The two UX Baseline failures were fixed during wrapup, each with a regression test, and every gate was re-run green.

### Manual verification performed: No

## Known Issues / Follow-ups

- **GATE DISCREPANCY (resolved at wrapup).** The implementer handoff reported UX Baseline / Keyboard & focus as PASS; it reproduced as FAIL (no focus return when the convergence form closed).
- **2D cases.** Studies hard-code `dimension: 3` (`crates/numerical-trust/src/study.rs`), and `rescale_block_mesh_cells` also refines the one-cell empty direction. A 2D case such as pitzDaily would get wrong refinement ratios and a 2-cell-thick refined mesh. Needs a design decision: detect the empty direction, refine only the others, and derive d from the mesh.
- **UI-thread copy.** `prepare_study` copies the whole case, including `polyMesh`, synchronously on the UI thread in `submit_form`. A large mesh may freeze frames with no progress shown (Progress feedback / Responsiveness budget). Not measured.
- **Study-start save error.** A failed save when a study starts is ignored (`let _ = self.store.save(…)` in `submit_form`). The end-of-study save reports its errors.
- **Mesh-convergence source.** The credibility record takes its mesh-convergence item from the case's latest completed study, not one tied to the selected run's mesh revision.
- **Existing study folder.** `prepare_study` copies silently into an existing `convergence-study-<id>` folder if `<project>.convergence.json` was removed.
- **No logging.** `numerical-trust` emits no `tracing` events for study start, finish, or failure.
- **Wireframe deviations (PASS).** "New Convergence Study…" sits in the region header rather than the page header. Ratio and tolerance are set in a form dialog. The result line adds `p` and the asymptotic ratio/band.
- **Intermittent menu test.** `gui::tests::test_standard_menus_and_roles` did not reproduce in 55 runs during wrapup. It dates from the walking skeleton (`9dfb80e`), and this epic does not touch it. Possibly a native `muda` menu race between parallel test threads.
- **Not yet checked on a real solver.** No WSL2 run was made. A √2 study on a real case belongs to the nightly reference-case gate (implementation-plan §7.1, "Roache grid convergence data set").
