# Epic notBBDU — Change History & Rollback — Implemented

## What Was Built

A new `crates/change-history` library crate holds an ordered, append-only change-history log
(field/old value/new value/timestamp), a suppress-and-replay engine, and dependency-graph
detection between changes — reading and extending the same `<project>.history.jsonl` file the
walking-skeleton's `crates/app/src/change_log.rs` wrote (that module is now replaced by this
crate). A new History & Trust screen (S-06, Change History region) composes the Change History
table and the dependency-conflict `AlertDialog` from the S-06 wireframe, wired into the
workflow bar's existing "History & Trust" tab.

## Deferrals

Count: 0
None

## Key Files

| File | Change |
|------|--------|
| `crates/change-history/Cargo.toml` | New crate |
| `crates/change-history/src/lib.rs` | `ChangeEntry`, `ChangeLog` (record/suppress/resolve_and_suppress/rebuild_full/diff/dependents_of), `append_entry`/`now_rfc3339` (moved from `app::change_log`) |
| `Cargo.toml` | Added `crates/change-history` workspace member |
| `crates/app/Cargo.toml` | Added `change-history` dependency |
| `crates/app/src/lib.rs` | Removed `pub mod change_log;` |
| `crates/app/src/change_log.rs` | Deleted — superseded by `crates/change-history` |
| `crates/app/src/screens/history_trust.rs` | New: History & Trust (S-06) screen — Loading/Empty/Error/Populated states, Change History table, dependency-conflict dialog |
| `crates/app/src/screens/mod.rs` | Registered `history_trust` module |
| `crates/app/src/screens/mesh_workspace.rs` | `submit_override` now calls `change_history::append_entry`/`ChangeEntry` |
| `crates/app/src/gui.rs` | `history_trust`/`history_trust_opened` fields, `render_history_trust`, wired to workflow-bar tab index 5; `now_rfc3339()` call sites repointed to `change_history` |
| `crates/app/src/cli.rs` | `now_rfc3339()` call site repointed to `change_history` |

## Spec Deviations

None.

## Key Decisions

- **Append-only, derived state.** Suppressing a change, or resolving a dependency conflict,
  never rewrites an earlier log entry — each is recorded as a new entry (`kind: "suppression"` /
  `"dependency_resolution"`) that marks an earlier one. "Is change #N suppressed" and "what does
  change #N currently reference" are derived by replaying the log, not stored as mutable flags.
  This keeps the on-disk log a true, tamper-evident append log (matching the pre-existing
  `change_log.rs` test's explicit "a true append, never an overwrite" guarantee) while still
  satisfying TOR-06-yOALijI's "change #41 should be updated consistently" and TOR-06-gIrS165's
  "the suppression itself [is] a new entry".
- **`ChangeEntry` is a strict superset of the old `ChangeLogEntry` schema** (every new field is
  `#[serde(default)]`), so `.history.jsonl` files written before this epic still parse — the
  file is extended, not replaced, per the pre-existing module's own doc comment.
- **Dependency model.** A change can optionally declare `patch_created`/`patch_referenced`; a
  dependency exists when a live change's effective `patch_referenced` matches another change's
  `patch_created`. This is a minimal, generic model sufficient for the TOR's own example
  ("change #41 references a patch created by change #37") without hardcoding patch-specific
  logic into the generic log.
- **Loading state.** `HistoryTrust::open` is a synchronous local file read (no background
  thread), so it resolves through `ScreenState::Loading` to Empty/Populated/Error within the
  same call — the state and its wireframe-matching text exist and are directly testable, but
  the live app never visibly parks in it.
- Design skills used: `frontend-design:frontend-design` (visual-design judgment on the Change
  History table and `AlertDialog`, composed from the existing `egui`/theme-token design system —
  no shadcn; this is a native app).

## TOR Coverage (self-assessment)

- TOR-06-euXu5ZG: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_eu_xu5zg_records_fifty_edits_in_order_with_field_old_new_timestamp`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_eu_xu5zg_opening_lists_fifty_edits_in_order`
- TOR-06-4WlJ8AX: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_4wl_j8ax_zero_recorded_changes_is_empty`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_4wl_j8ax_zero_changes_enters_empty_with_exact_text`
- TOR-06-iTPXv3J: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_i_tp_xv3j_suppress_with_no_dependency_rebuilds_and_diffs_exactly`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_i_tp_xv3j_suppress_with_no_dependency_persists_and_updates_state`
- TOR-06-XJQfbcf: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_xj_qfbcf_suppress_blocked_names_dependent_change`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_xj_qfbcf_suppress_blocked_opens_dialog_naming_dependent`
- TOR-06-yOALijI: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_yo_al_ij_i_resolve_and_suppress_updates_dependent_consistently`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_yo_al_ij_i_and_g_ir_s165_resolve_and_suppress_persists_consistently`
- TOR-06-gIrS165: PASS — `crates/change-history/src/lib.rs::tests::test_tor_06_g_ir_s165_suppression_recorded_as_new_entry`, `crates/app/src/screens/history_trust.rs::tests::test_tor_06_yo_al_ij_i_and_g_ir_s165_resolve_and_suppress_persists_consistently`

## Verification Results (self-assessment)

- Build (`cargo build --workspace`): PASS
- Lint (`cargo clippy --workspace --all-targets -- -D warnings`): PASS
- Format (`cargo fmt --all --check`): PASS
- Tests (`cargo test --workspace`): PASS — 76 tests in `app` (incl. 6 new TOR tests + 1 migrated
  mesh-override test), 11 in `change-history`, all other crates unchanged and green
- Run (`cargo run -- --version`): PASS — `orion v0.1.0`, exit 0
- UX Baseline (UI epic): screen states PASS (Loading/Empty/Error/Populated all implemented and
  reachable); keyboard & focus PASS (dependency-conflict dialog traps Escape, defaults focus to
  the safe "Cancel", mirroring the existing mesh-override dialog pattern); forms N/A (no form
  fields on this screen); destructive actions PASS (suppression is reversible via Undo through
  the existing generic `ProjectState` undo hook — no separate confirmation needed per the
  existing override-dialog precedent); navigation PASS (unique heading via
  `page_heading_for_tab`, workflow-bar tab marks current state)
