# Epic hjPfSiw (distance-refinement-shells) — Implemented

## What Was Built

The Mesh Workspace (S-02) has a "Refinement shells" section: a "Use refinement shells" checkbox (off by
default, "Refinement shells: off"), the chord line ("Chord: 1000 mm (the geometry's X extent)"), and, when
checked, empty "Shell inner distance (mm)", "Growth ratio" and "Shell count" fields with their errors next to
them, plus a list of the shells in mm and chords. Shell k reaches d0·r^(k−1) at level Max level − k. The shells
merge with the automatic near-surface block into the single `mode distance` entry for the geometry (the higher
level at every distance); the block stays as a read-only row. Meshing is refused before any file is written when
the estimated cell count exceeds `maxGlobalCells` (50000000). Shells are saved with the project (older projects
open with them off) and each mesh run's change-history entry records them or "Refinement shells: off".

## Deferrals

Count: 0

None

## Key Files

| File | Change |
|---|---|
| `crates/meshing/src/refinement_shells.rs` (new) | `ShellSettings`, parse/validate with the TOR messages, `merged_levels`/`distance_levels`, `estimate_cells`, `cell_limit_problem`, `MAX_GLOBAL_CELLS` |
| `crates/meshing/src/case_writer.rs` | `MeshSettings::shells` (`serde(default)`), validation, merged entry, `maxGlobalCells` from the constant |
| `crates/app/src/screens/mesh_resolution.rs` | Shell fields, list, chord, history text, parse with field errors, cell-limit check |
| `crates/app/src/screens/mesh_workspace.rs` | `begin_mesh` refusal with the named message |
| `crates/app/src/state_history.rs` | Shells shown in the undo/history diff |
| `crates/app/src/screens/mesh_workspace_shells_tests.rs` (new) | egui-frame tests for six anchors |
| `crates/meshing/tests/real_solver_wing_box.rs` | Real MSH-12.1 check on v2406 and OpenFOAM 11 |
| `docs/design-notes.md` | Decision 111: union merge, block stays visible, estimate is an upper bound |

## Spec Deviations

| TOR ID | As-Written | As-Implemented | Reason |
|---|---|---|---|

(none)

## Key Decisions

- The cell-count estimate is an upper bound from the geometry's bounding box (clipped to the domain), so it
  can refuse a thin body whose real count is lower; the message says "about".
- Shells with a Max level above the shell count are allowed; a count above Max level is refused (level < 0).
- Saving with invalid shell drafts keeps the last run's settings (existing behaviour of `settings_for_save`).

## TOR Coverage (self-assessment)

All eight anchors PASS. TOR-02-xKYbvAw on both OpenFOAM v2406 and OpenFOAM 11: cells 90–110 mm from the wing
are level 3–4 (want 4 ± 1), 450–550 mm level 2–3 (want 3 ± 1), 900–1100 mm level 2 (want 2 ± 1); identical
cell counts (1323898) on both. The on-screen S-02 section is covered by egui-frame tests, not seen in the
running window.

## Verification Results (self-assessment)

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`
(twice), `cargo build --release`, `cargo run -- --version` (`orion v0.1.0`): pass.
Real: `real_tor_02_xkybvaw_shells_set_the_cell_levels_at_0_1_0_5_and_1_0_chord` passes on both versions.
