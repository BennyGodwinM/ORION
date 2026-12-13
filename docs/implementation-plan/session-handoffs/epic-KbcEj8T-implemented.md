# Epic KbcEj8T — Numerical Trust (Mesh Convergence / GCI) — Implemented

## What Was Built

A new `crates/numerical-trust` library crate holds:
- a Richardson-extrapolation / Grid Convergence Index engine (Celik et al. 2008 procedure, the standardized form of Roache's GCI);
- a Pass/Fail verdict against a stated tolerance, plus an asymptotic-range check;
- a three-mesh convergence-study queue (refined case copies → mesh → solve → read cell counts and final force coefficients → GCI per chosen quantity);
- the four-item credibility record, and a built-in validation reference library.

The History & Trust screen (S-06) gains two regions: the "Mesh Convergence / GCI Study" region with its "New Convergence Study…" form, and the Credibility Record card. The card's "Attach to Report" action puts the record into the Post-Processing (S-05) Report Preview and the exported report.

## Deferrals

Count: 0
None

## Key Files

| File | Change |
|------|--------|
| `Cargo.toml` | Added `crates/numerical-trust` workspace member |
| `crates/numerical-trust/Cargo.toml` | New crate |
| `crates/numerical-trust/src/lib.rs` | Module registry |
| `crates/numerical-trust/src/gci.rs` | `compute_gci` (apparent order p by fixed-point iteration, φ_ext, e_a21, e_ext21, GCI_fine21, GCI_32, asymptotic ratio), `GciError`, `SAFETY_FACTOR_THREE_GRID = 1.25` |
| `crates/numerical-trust/src/verdict.rs` | `verdict`, `validate_tolerance`, `asymptotic_range_check`, `ASYMPTOTIC_BAND = 0.10` |
| `crates/numerical-trust/src/study.rs` | `RefinementRatio`, `OutputQuantity`, `prepare_study`, `ConvergenceStudy`, `run_study`, `compute_results`, `StudyStore` (`<project>.convergence.json`) |
| `crates/numerical-trust/src/credibility.rs` | `CredibilityRecord`, `build_record`, `report_lines`, `CredibilityStore` (`<project>.credibility.json`) |
| `crates/numerical-trust/src/reference_library.rs` | Built-in validation reference library (data source and stated tolerance for each entry) |
| `crates/meshing/src/case_writer.rs` | `rescale_block_mesh_cells` (refines every `hex` block's cell counts by a factor) |
| `crates/post-processing/src/report.rs` | `append_credibility_section` |
| `crates/app/Cargo.toml` | Added `numerical-trust` dependency |
| `crates/app/src/screens/mod.rs` | Registered `convergence_study`, `credibility_record` |
| `crates/app/src/screens/convergence_study.rs` | New: S-06 Convergence Study region and form (Loading/Empty/Error/Populated) |
| `crates/app/src/screens/credibility_record.rs` | New: S-06 Credibility Record card (Loading/Empty/Error/Populated), Attach to Report, toast |
| `crates/app/src/screens/history_trust.rs` | Owns both new panels; `open_trust_regions`, `render_trust_regions` |
| `crates/app/src/screens/post_processing.rs` | `attached_credibility`, `report_preview_lines`, `report_text` |
| `crates/app/src/gui.rs` | Opens and renders the trust regions, passes the Mesh Workspace core count, moves "Attach to Report" into S-05; export uses `report_text` |

## Spec Deviations

| TOR ID | As-Written | As-Implemented | Reason |
|--------|------------|----------------|--------|

(none)

## Key Decisions

- **GCI procedure: Celik et al. 2008 (J. Fluids Eng. 130(7) 078001).**
  - The representative cell size is `h = N^(-1/d)`, taken from the *measured* cell counts (`constant/polyMesh/owner`). Because snappyHexMesh never produces exactly r³ times the cells, the ratios r21 and r32 come from the meshes as built, not from the requested ratio, and the order iteration handles r21 ≠ r32.
  - App studies use d = 3. Fs = 1.25.
  - It is validated two ways: against the published worked example (Table 1) within 1 % (MSH-39), and against a manufactured 2:1 solution to 1e-9.
- **No silent fallbacks.**
  - A zero difference between meshes, a zero fine-mesh value, a non-finite input, a ratio that is not greater than 1, or a non-converging order iteration is a named `GciError`.
  - A case that writes no forceCoeffs file, has no mesh, or whose solver fails stops the study with a named reason. A GCI is shown only once all three cases have succeeded.
- **Asymptotic-range check.** It tests `GCI_32 / (r21^p · GCI_21)` within ±10 % of 1, using the named constant `ASYMPTOTIC_BAND`. The band is displayed next to the result, so "Pass" is never unexplained.
- **How the refined meshes are made.**
  - `prepare_study` copies the case to a sibling folder, `convergence-study-<id>/mesh-0..2`.
  - `mesh-0` is the original with its mesh. `mesh-1` and `mesh-2` have their blockMesh background cell counts multiplied by r and r² (√2 from 20³ gives 28³ and 40³) and no `polyMesh`, so they are meshed again.
  - snappyHexMesh refinement levels are relative to the background mesh, so scaling the background scales the whole mesh.
  - Solver output (`postProcessing`, `processor*`, time directories other than `0`) is not copied.
- **All three runs go through one queue**, including the original. A study solves the original again in `mesh-0` rather than reusing an earlier run, so all three results come from the same solver settings and run conditions.
  - Each case is meshed if it has no mesh, then solved, one after another on a background thread.
  - A run that finishes without meeting its convergence criteria still gives a usable value for the GCI. Iterative convergence is reported separately, as its own credibility-record item.
- **Credibility record.**
  - Mesh convergence comes from the latest completed study for the current case.
  - Iterative convergence comes from the selected run's `RunStatusRecord::Converged`.
  - The two bases are chosen per run from the reference library and saved in `<project>.credibility.json`.
  - A basis that cites an id the library does not have is a named error, never shown as Done.
- **Reference library entries come only from the specification's own acceptance tolerances** (MSH-39, PHY-20/PST-08, MSH-13, MSH-07, ADV-04). Catalogue cases with no stated data source or tolerance are left out, never given an invented one.
- **Attach to Report.**
  - The card hands the record's report lines to the app, which stores them on the Post-Processing screen. They appear in the Report Preview and in the exported report (`PostProcessing::report_text`).
  - `post_processing::report::append_credibility_section` takes plain lines, so `post-processing` does not depend on `numerical-trust`, which depends on `post-processing`.
  - The toast is a timed text line (4 s). No toast widget existed in the design system yet.
- **No change-history entry for starting a study.** The plan mentioned one, but a study is not an edit to the case, and offering "Suppress this change" for it would be meaningless. No TOR requires the entry.
- **Region titles are strong labels, not headings**, so S-06 keeps a single visible heading (Navigation baseline).
- **Real-solver check.** A √2 study on a real case under WSL2 was not run in this session. It belongs to the nightly reference-case gate (implementation-plan §7.1, "Roache grid convergence data set"). The host-side tests use the scripted test backend and a fake solver that writes the same OpenFOAM `owner` and `forceCoeffs.dat` files the real utilities write.
- **Intermittent test, not from this epic.** `gui::tests::test_standard_menus_and_roles` failed once in about six full `cargo test -p app` runs and passed on every rerun. It builds a native `muda` menu, which this epic does not touch.
- Design skills used: `frontend-design:frontend-design` (hierarchy only, within the existing theme tokens; Pass/Fail/Not Done are always written out as words, with `error_fg_color` as a secondary signal).

## TOR Coverage (self-assessment)

- TOR-07-NFsnsuB: PASS
  - Tests: `crates/numerical-trust/src/study.rs:688`, `crates/app/src/screens/convergence_study.rs:631`, `crates/meshing/src/case_writer.rs:323`.
  - Implementation: `prepare_study` (`study.rs:240`), `ConvergenceStudy::new`, `run_study` (`study.rs:427`), and `ConvergenceStudyPanel::submit_form` (`convergence_study.rs:200`), which the "New Convergence Study…" form's "Start study" button calls.
  - The tests check 28³/40³ meshes from a √2 ratio, three Queued cases, blockMesh started for the two new meshes, and simpleFoam for all three.
- TOR-07-m4G4lEn: PASS
  - Tests: `crates/numerical-trust/src/gci.rs:216`, `gci.rs:243`, `study.rs:766`, `crates/app/src/screens/convergence_study.rs:684`.
  - Implementation: `compute_gci` (`gci.rs:114`), `compute_results` (`study.rs:371`), `ConvergenceStudyPanel::result_line` (`convergence_study.rs:323`).
- TOR-07-oj6yD5f: PASS
  - Tests: `crates/numerical-trust/src/verdict.rs:72`, `verdict.rs:85`, `crates/app/src/screens/convergence_study.rs:708`.
  - Implementation: `verdict` (`verdict.rs:47`), `asymptotic_range_check` (`verdict.rs:57`), `result_line` (`convergence_study.rs:323`).
- TOR-07-96GojK7: PASS
  - Tests: `crates/numerical-trust/src/credibility.rs:254`, `crates/app/src/screens/credibility_record.rs:366`. The second asserts the rendered card's text.
  - Implementation: `build_record` (`credibility.rs:164`) and the card's Item/Status table.
- TOR-07-6iiNBJ9: PASS
  - Tests: `crates/app/src/screens/credibility_record.rs:458`, `crates/post-processing/src/report.rs:96`, `crates/numerical-trust/src/credibility.rs:336`.
  - Implementation: `CredibilityPanel::attach_to_report` (`credibility_record.rs:157`), `gui.rs:878`, `PostProcessing::report_preview_lines` (`post_processing.rs:529`), `append_credibility_section` (`report.rs:45`).
- TOR-07-vX3k9qZ: PASS
  - Tests: `crates/numerical-trust/src/credibility.rs:300`, `crates/numerical-trust/src/reference_library.rs:62`, `crates/app/src/screens/credibility_record.rs:399`.
  - Implementation: `reference_text` (`credibility.rs:144`), `reference_library::LIBRARY`.

## Verification Results (self-assessment)

- Build (`cargo build --release`): PASS
- Lint (`cargo clippy --workspace --all-targets -- -D warnings`): PASS
- Format (`cargo fmt --all --check`): PASS
- Tests (`cargo test --workspace`): PASS
  - 115 in `app` (13 new), 21 in `numerical-trust` (new), 1 new in `post-processing`, 2 new in `meshing`; all other crates unchanged and green.
  - One intermittent pre-existing menu test is noted under Key Decisions.
- Run (`cargo run -- --version`): PASS — `orion v0.1.0`, exit 0.
- UX Baseline (UI epic):
  - Screen states: PASS. The convergence region has Loading ("Running convergence study — mesh N of 3: …"), Empty ("No convergence study yet for this case."), Error (named problem plus next action), and Populated. The credibility card has Loading, Empty ("No runs yet — run the solver to create a credibility record."), Error, and Populated.
  - Keyboard & focus: PASS. The form opens with focus on the safe "Cancel", Escape closes it, and every control is a standard focusable egui widget.
  - Forms: PASS. Every field is labelled (`labelled_by`), each error is shown as text next to its field, and focus moves to the first invalid field after a failed submit.
  - Destructive actions: N/A. Nothing irreversible was added: starting a study creates new folders only, and "Cancel study" stops the run but keeps earlier results.
  - Progress feedback: PASS. The study shows a spinner and progress text immediately, plus a "Cancel study" control.
  - Navigation: PASS. Region titles are strong labels, so S-06 keeps a single heading.
  - Contrast and reduced motion: PASS. The regions use only the existing theme tokens and egui visuals, with the same spinner pattern as the other screens (animation time is zeroed under reduced motion).
  - Layout floor (1024 × 768): CANNOT VERIFY in this session. Logic tests render at 1024 × 768 but no visual review was done; recommend a manual `cargo run` check during wrapup.
  - Undo: bases selection and study start are not routed through the change history, consistent with the decision above.
  - Desktop conventions: unchanged.
