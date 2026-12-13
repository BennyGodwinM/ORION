# Epic KkBQccl — Implemented (handoff)

## What Was Built

Force and moment monitoring is now an explicit Case Setup choice ("Monitor forces and moments",
off until switched on). With it on, the wizard requires the following, each validated with no
prefill:
- the moment centre (project unit);
- the freestream density;
- the reference length and area (project unit and its square);
- the drag and lift directions.

These are written to the `forces` and `forceCoeffs` function objects in SI: `CofR` in metres,
`rho rhoInf`, unit directions, `pitchAxis` = lift × drag, and output with at least 12 significant
digits. With monitoring off, no force function object is written, and earlier ones are removed.

Post-Processing reports:
- moments about that centre;
- N / N·m for any density, including exactly 1;
- an "Along the case axes" table (Drag, Lift, Pitching moment);
- an explicit monitoring-off empty state.

Validated on the real OpenFOAM v2406 and OpenFOAM 11. This also fixes #63: the pitch axis is
(0 1 0) on both versions, and Cm has the same sign on both.

## Deferrals

Count: 0
None

## Key Files

| File | Change |
|---|---|
| `crates/case-writer/src/units.rs` (new) | `LengthUnit` moved here from `meshing::case_writer`, the one conversion table (re-exported by meshing); `label()`, `area_to_square_metres()` |
| `crates/case-writer/src/wizard_state.rs` | `force_monitoring` and the new fields/`FieldId`s; `force_references(unit) -> ForceReferences` (SI); parsers for signed values, density, and directions; no chord prefill; history fields + legacy-name migration; `migrate_legacy_reference_units` |
| `crates/case-writer/src/dict_writer.rs` | `write_case(.., unit)`; monitoring off removes the force objects; on rewrites them (no more skip); `forceCoeffs1` from `ForceReferences`; top-level `writePrecision` ≥ 12; fixed constants removed |
| `crates/case-writer/src/forces_function_object.rs` | `write_forces_function_objects(.., &ForceReferences)` (remove-then-insert), `DENSITY_MARKER`, per-object `writePrecision 12` |
| `crates/case-writer/src/functions_block.rs` | `functions_entry_names` |
| `crates/meshing/src/case_writer.rs` | Re-exports `LengthUnit` (small hunk) |
| `crates/post-processing/src/forces_reader.rs` | `MonitoringOff` state, density-marker units, `ForceAxes` / `AxisComponents`; real v2406 10-column and real OpenFOAM 11 13-number force files now read |
| `crates/run-control/src/force_coeffs.rs` | Coefficient columns read by name from the file's header (real v2406 layout differs from the documented one) |
| `crates/app/src/screens/case_setup_wizard.rs` | Checkbox, fields, pitch read-out, Review lines; `length_unit` |
| `crates/app/src/screens/post_processing.rs` | Monitoring-off text, moment-centre caption, axis table |
| `crates/app/src/gui.rs` | Passes the project unit to Case Setup (one line) |
| `crates/app/src/gui/tests.rs` | Retargeted TOR-05-vVxfHwY test; S-05 tests; real-solver test `test_tor_05_v23a6l9_tor_03_pgmejav_tor_05_omemqqu_real_forces_on_both_versions` |
| `docs/design-notes.md` | Citation retargeted |

## Spec Deviations

| TOR ID | As-Written | As-Implemented | Reason |
|---|---|---|---|
| — | — | — | No deviation |

## Key Decisions

- **Pitch axis:** the user never enters it. It is derived as lift × drag, the frame OpenFOAM v2406
  uses itself (`cartesian(CofR, e3=liftDir, e1=dragDir)`), and written explicitly so OpenFOAM 11
  uses the same one (#63).
- **Density marker:** a `// ORION: rhoInf is the freestream density …` comment in each force
  block tells a deliberate 1 kg/m³ (N) apart from a pre-epic `rhoInf 1` (per unit density). The
  reader's copy of the string is pinned to the writer's by a test.
- **Coefficient columns:** read from the file's own `# Time …` header. A real v2406
  `coefficient.dat` is `Time Cd Cd(f) Cd(r) Cl Cl(f) Cl(r) CmPitch …`, not the documented
  `Time Cd Cs Cl CmRoll CmPitch`. The live plot had been showing Cd(r) as Cl and Cl(f) as Cm on
  v2406.
- **Legacy projects** (metre lRef/Aref): converted once to the project unit. Monitoring stays
  off (TOR-03-U7VCOFp: off until the user switches it on), so a re-Solve of an old project writes
  no force objects until the user turns monitoring on and enters the moment centre and density.
- **Monitoring off** removes only the force objects ORION writes — `forceCoeffs1` and
  `<patch>_forces` for this case's own patches. A user's own function object (e.g.
  `myprobe_forces`) is kept.
- **writePrecision trade-off:** v2406 takes the per-object `writePrecision 12`. OpenFOAM 11 only
  honours the global `controlDict` value, so it is raised to 12 while monitoring is on, which also
  writes field files at 12 digits. The line records the previous value
  (`// ORION: raised for force output (was: …)`), and switching monitoring off restores it.
- **Reading solver output safely:** only lines that end in a newline are read (a line still being
  written is never parsed). v2406's `force.dat` and `moment.dat` are paired by their latest common
  time.
- **Real-solver test work-arounds:**
  - It meshes on 2 cores, because of issue #80 (a 1-core mesh runs `-parallel`, which v2406
    aborts).
  - On OpenFOAM 11 it runs `reconstructPar -constant` by hand, because of issue #95 (filed here:
    `reconstructParMesh` on 11 only prints a deprecation notice, so the app's parallel mesh never reaches the case root).
  - Remove both once those issues are fixed.
- **Design skills used:** frontend-design:frontend-design (no shadcn; egui app).

## TOR Coverage (self-assessment)

| TOR | Verdict | Test | Implementation |
|---|---|---|---|
| TOR-03-U7VCOFp | PASS | `case_setup_wizard.rs` `test_tor_03_u7vcofp_checkbox_unchecked_review_off_solve_enabled_no_force_objects`; `dict_writer.rs` `test_tor_03_u7vcofp_monitoring_off_writes_no_forces_objects_and_removes_old_ones` | `dict_writer::write_case` / `remove_force_function_objects`; `render_force_monitoring` |
| TOR-03-N4s1gMg | PASS | `test_tor_03_n4s1gmg_check_shows_empty_fields_missing_z_message_and_focus`; `wizard_state` `test_tor_03_n4s1gmg_*` | `WizardState::force_references`, `parse_signed` |
| TOR-03-Wd0rSt2 | PASS | `test_tor_03_wd0rst2_density_zero_message_focus_solve_disabled` | `parse_density` |
| TOR-03-vR41Xtr | PASS | `test_tor_03_vr41xtr_review_shows_mm_and_controldict_has_metres`; `test_tor_03_vr41xtr_mm_moment_centre_written_as_metres` | `force_references` (`to_metres`), `forces_function_object_text`, `append_force_coeffs_function_object` |
| TOR-03-M4puXO2 | PASS | `test_tor_03_m4puxo2_review_and_force_coeffs_values`; `test_tor_03_m4puxo2_lref_aref_si_and_maguinf_inlet_speed` | `force_references`, `force_coeffs_config` |
| TOR-03-CalFuzr | PASS | `test_tor_03_calfuzr_review_and_rho_entries`; `test_tor_03_calfuzr_rho_rhoinf_written` | Force-object writers |
| TOR-03-PgMEjaV | PASS | `test_tor_03_pgmejav_review_shows_derived_pitch`; `test_tor_03_pgmejav_unit_directions_and_derived_pitch`; real test (pitch axis (0 1 0) in both versions' headers) | `ForceReferences::pitch_axis`, `force_coeffs_config` |
| TOR-03-hwXMIep | PASS | `test_tor_03_hwxmiep_zero_directions_refused_tiny_accepted`; `wizard_state` `test_tor_03_hwxmiep_*` | `parse_direction` |
| TOR-03-96e74mF | PASS | `test_tor_03_96e74mf_non_perpendicular_lift_refused_within_tolerance_accepted`; `wizard_state` `test_tor_03_96e74mf_*` | `force_references` |
| TOR-05-vVxfHwY | PASS | `gui/tests.rs` `test_tor_05_vvxfhwy_force_breakdown_lists_every_patch_and_total_matching_forces_output`; real v2406 and OF11 file-format tests in `forces_reader.rs` | `read_force_breakdown`, `render_force_table` |
| TOR-05-V23A6L9 | PASS | Real test: \|M_B − (M_A − r×F_A)\| = 2.6e-14 on both versions (bound 4.4e-10); Cm_B equal to (M_B·p)/q; ≥ 12 digits; `dict_writer` `test_tor_05_v23a6l9_write_precision_at_least_12` | Writers (`writePrecision`); OpenFOAM's own `forces` output (no app-side transfer) |
| TOR-05-iCIHWPF | PASS | `test_tor_05_icihwpf_axis_columns_rendered_from_case_axes`; `forces_reader` `test_tor_05_icihwpf_axis_components_from_vectors` | `ForceAxes::components`, `render_axis_table` |
| TOR-05-38fDxPS | PASS | `test_s05_force_breakdown_empty_and_error_states_are_explicit`; `test_tor_05_38fdxps_no_forces_objects_is_monitoring_off` | `monitoring_was_off`, `FORCE_MONITORING_OFF_TEXT` |
| TOR-05-OmeMQqU | PASS | `test_tor_05_omemqqu_labels_n_and_nm_for_density_one`; `test_tor_05_omemqqu_density_one_with_marker_is_newtons`; real test (F, M scale by 1.225 within 1e-9; N / N·m) | Density marker, `read_force_breakdown` |

## Verification Results (self-assessment)

- **fmt:** PASS.
- **clippy -D warnings** (debug and `--release`, repo `clippy.toml`): PASS.
- **cargo test --workspace:** PASS twice (675 passed, 0 failed, 9 ignored).
- **cargo build --release:** PASS.
- **`--version`:** PASS (`orion v0.1.0`, exit 0).
- **Real solvers** (WSL `Ubuntu`, OpenFOAM v2406 and 11): PASS for
  `test_tor_05_v23a6l9_tor_03_pgmejav_tor_05_omemqqu_real_forces_on_both_versions`.
  - v2406: Cm_A 6.699843639712e-4.
  - OpenFOAM 11: Cm_A 6.697225567879e-4, the same sign (difference 3.9e-4 relative, from the
    different solvers).
- **`tor-lifecycle sweep TOR-05-2qbyXRx`:** exit 0. `check --base develop`: 0 own-branch, 0 blocking.
- **UX Baseline** (egui tests):
  - Labels are associated with fields (`text_field` uses `labelled_by`).
  - Errors appear in text next to the field, and focus moves to the first invalid field.
  - Empty and error states are explicit.
  - The 1024 × 768 floor is held by the existing S-05 reachability test.
- **Manual on-screen review:** a manual `cargo run` look at S-03 and S-05 was not done in this
  session. The egui tests drive the real screens.
