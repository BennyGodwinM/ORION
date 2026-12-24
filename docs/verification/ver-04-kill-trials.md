# VER-04: stop (kill) trials

Requirement VER-04: the application loses no data when it is killed at 1,000 random times during
editing, meshing and solving. VER-04.1: trials losing more than the REL-01 / REL-12 limits = 0.

Run on 2026-12-24, Linux container (4 cores, shared), OpenFOAM v2406.

| Kind | What is killed | Trials | Over the limit | Worst loss |
| --- | --- | --- | --- | --- |
| Editing | a child process using ORION's `BackgroundWriter`, interval scaled to 30 ms | 1,000 | 0 | 56 ms |
| GUI, Case Setup field | the real `orion` executable, autosave 1 s | 30 | 0 | 1.01 s (limit 1.25 s) |
| GUI, Mesh Workspace field | the real `orion` executable, autosave 1 s | 30 | 0 | 0.93 s (limit 1.25 s) |
| GUI, default interval | the real `orion` executable, autosave 60 s | 4 | 0 | 35.5 s (limit 60.25 s) |
| Solving | `simpleFoam` on pitzDaily | 60 | 0 | 20 iterations (write interval 20) |
| Meshing | `blockMesh` | 30 | 0 | re-run always `Mesh OK` |
| Meshing | `snappyHexMesh` in ORION's mesh step, 22 serial and 18 on 2 cores | 40 | 0 | re-run always passes |

Total: 1,194 kills, 0 over the limits.

The GUI trials check the project with ORION's loader (`autosave::recover`), then start the
application again, click "Recover", press Ctrl+S and check the saved file. They run on Linux
under Xvfb, so the Windows executable and `TerminateProcess` are not exercised here.

In the `snappyHexMesh` trials, 1 kill left a mesh `checkMesh` refused. After the other 39 the
folder held a whole mesh (normally the `blockMesh` background), but the mesh step still
reported a failure at the `snappyHexMesh` stage, never success. 3 runs that ended before their
kill are not counted.

## Why the 30 ms interval stands for 60 s

The loss is bounded by the interval plus the time to write, whatever the interval's length, so
scaling it makes the 1,000 kills tighter, not looser. The real executable is also checked at
1 s (the smallest setting) and at the 60 s default. The slack (250 ms) is unchanged.

## Finding, fixed

The real GUI did not autosave while an edit to a change-history field (mesh settings, geometry,
core count) was still going on, until it paused. Typing with short gaps lost edits 5.3 s old at a
1 s interval, and would lose more than 60 s of work at the default after a longer unbroken edit.
The autosave now writes the pending history entries and then the recovery copy when the interval
is up. An edit that runs across an autosave is therefore two history entries.
Regression test: `test_ver_04_an_edit_still_going_on_is_autosaved_when_the_interval_is_up`.

## Re-run

```
export ORION_OPENFOAM_BASHRC=/usr/lib/openfoam/openfoam2406/etc/bashrc
ORION_VER04_SOLVE_TRIALS=60 cargo test -p app --test ver_04_kill_trials -- --include-ignored --nocapture
cargo test -p app --test ver_04_gui_kills -- --ignored --nocapture      # needs Xvfb, xdotool
cargo test -p app --test ver_04_snappy_kills -- --ignored --nocapture
```

Run times: editing about 6 min, solving 3 min, GUI 16 min (1 s) and 5 min (60 s), snappy 12 min.
