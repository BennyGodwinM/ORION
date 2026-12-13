# Golden files from earlier formats (issue #118)

Files written by earlier versions of the app must keep opening. Everything here is output of the
app's own serializers at the commit named by its folder; the commit was checked out in a scratch
worktree, and a temporary test (not committed) wrote the files with that commit's code. Nothing
here was written or edited by hand. What is *not* historical is said below.

| Folder | Commit | What it holds, and where its values come from |
| --- | --- | --- |
| `7c0afdb/` | 7c0afdb (2026-11-17) | The first project-state format: a bare project file with geometry and a mesh run (no `layer_coverage`, case setup, run settings or histories). Values: that commit's own test fixture `non_trivial_state()`. |
| `e6505f1/` | e6505f1 (2026-11-18) | Three stamped project files, a run history and a change history. The project fixture is that commit's `non_trivial_state()`; the mesh outcome in each is the output of that commit's real `run_mesh_sequence` on its stub backend: a passing run (`Wing Study`: five parsed checkMesh checks), a run whose snappyHexMesh exited 1 (`Failed Mesh`), and a run on an unreachable distribution (`Unreachable Mesh`). `Wing Study.runs.json` (`RunHistory::save`) and `Wing Study.history.jsonl` (`change_history::append_entry`) were written by that commit's writers; the *values* in them (three run records, two entries) were chosen in the dump test, not taken from an earlier fixture. |
| `89ca4b3/` | 89ca4b3 (2026-11-22) | `app-state.json` as the crash-safe state file first wrote it: window, active tab and last project only. Values: a `PersistedState` literal in the dump test, written with that commit's `serde_json::to_vec_pretty`. |
| `e80eb5f-parent/` | the parent of e80eb5f (2026-11-23) | `app-state.json` before the dock layout (#124) and the General settings (#73). Same method. |
| `enum-variants.json` | e6505f1 | Every variant of the persisted enums that existed then, serialized by that commit's derives (a `match` over every variant must compile there, so none is missing). |

These files are *not* historical, they record the current format at the time of writing:

| File | What it is |
| --- | --- |
| `enum-variants-current.json` | Variant names of persisted enums newer than e6505f1 (`ThemeChoice`, `ZoneShape`, `OpenFoamVersion`), read from the sources when first recorded. Never shrinks. |
| `schema/*.keys.txt` | The key tree of fully populated current `ProjectState`, `PersistedState`, `RunHistory` and `ChangeEntry` values: one `path: kind` line per key (`kind` is `integer`, `float`, `string`, `bool`, `array` or `object`). |

## The guards

* `tests/golden_old_projects.rs` and `gui::tests::test_issue_118_*` open each golden file with
  today's code and assert every field.
* `project_state::schema_guard_tests` compares the key trees with `schema/` (a field added, removed,
  renamed or changed in kind fails, naming its path and the kinds), requires every data variant of
  every persisted enum to be set in a populated fixture, refuses types it cannot read (a
  hand-written `impl Serialize`, `untagged`/`tag`, `with`/`serialize_with`, `into`; type aliases
  and `use .. as` renames are followed), finds every `Serialize` enum reachable from the persisted
  types by scanning the sources, and requires each to be in a manifest with all its recorded
  variants still present.

## When a guard fails

Fix the code, not the golden files. A new field needs `#[serde(default)]` (or a migration); a
renamed or removed variant or field needs a serde alias or migration. Add a golden file from the
old format when a format changes in a way the old files cannot express. Then update the snapshots
with `ORION_BLESS_SCHEMA=1 cargo test -p app --lib issue_118`. Never edit or regenerate a
historical golden file.
