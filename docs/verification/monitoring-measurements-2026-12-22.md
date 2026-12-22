# Monitoring and post-processing measurements, 22 December 2026

How each MON check was run, with the numbers, and where a stand-in replaces a check that
needs a machine the cloud container does not have. Items marked **Substitute** are for Benny
to review: they are the best check available without Windows or a GPU, and say what a real
run on the reference machine would add.

## Real 10,000-iteration run (MON-01, MON-02, MON-21)

`crates/run-control/tests/real_mon_10000_iterations.rs`, opt-in with `ORION_REAL_MON=1`
(OpenFOAM v2406 at `/usr/lib/openfoam/openfoam2406`, about 9 minutes). The steady pitzDaily
tutorial, with `residualControl` removed, runs 10,000 iterations through ORION's own
`RunSession` and `Wsl2Bridge` (the `wsl.exe` route, with a shim on Linux). `writeInterval` is 1
and `purgeWrite` is 5, so the solver writes a time directory every iteration. A second thread
reads the newest time directory's fields with the post-processing field reader the whole time.

| Check | Limit | Measured |
|---|---|---|
| MON-01.1 panel values that differ from the last log values | 0 | 0 of 123,962 compared (at every 5 ms poll: time and clock time against the last `Time =` and `ClockTime =` found by plain text search) |
| MON-01.2 delay from a log line to the panel | under 1 s | line leaves the solver's pipe to the session has it: median 48 ms, 99th percentile 164 ms, worst 611 ms (polled every 5 ms here; the GUI polls every 100 ms to 1 s, `live_repaint_interval`, so the worst case adds at most 1 s of repaint wait: under 2 s even then, median under 0.2 s) |
| MON-02.2 missing points in 10,000 iterations | 0 | 0 (10,000 samples, 1 to 10,000, one per `Time =` line in the log) |
| MON-21.1 solver write errors while the application reads | 0 | 0 (no `FOAM FATAL`, no write error in the log; 54,782 whole field reads, 95,458 reads that said "incomplete" or "not written yet", 0 wrong values or cell counts, 0 panics; times 9996 to 10,000 on disk) |

The delay uses a stamp made by a small perl filter in the shim the moment each `Time =` line
leaves the solver's pipe, so it includes the bridge's own polling and nothing from the GUI.
MON-02.1 (points equal to the log) is the existing `real_residual_log` test run on the saved
log (`ORION_REAL_LOG=/tmp/orion-mon-solver.log`).

## Frame rates on a wgpu device (MON-10.1, MON-20.2) — Substitute

The cloud container has no GPU. `crates/app/src/gpu_probe.rs` makes a headless `wgpu` device
on the lavapipe software Vulkan driver (`/opt/lavapipe`) with a 1920 x 1080 target. A
software rasteriser is slower than any GPU, so a rate that holds there holds on a GPU. A miss
is not a miss on a GPU.

Run with `ORION_REAL_GPU=1 cargo test --release -p app --lib -- _gpu_ --nocapture
--test-threads=1` (the two tests must not share the CPU).

- **MON-20.2** (`viewport::tests::test_mon_20_gpu_frame_rate_of_a_10_million_cell_view`): the
  3D view of a 10-million-cell block (215 cells a side; the view draws the boundary faces and
  the cut plane) through ORION's own mesh pipeline, orbiting. Full quality: 647,150 triangles,
  15 frames per second. **Low quality (a quarter of the cells): 161,786 triangles, 54 to 57
  frames per second, limit 30.**
- **MON-10.1** (`plot_series::tests::test_mon_10_gpu_frame_rate_of_a_5_million_point_history`):
  a 5-million-point history, thinned to 2,000 points, as a whole egui frame through
  `egui_wgpu`. ORION's own share (layout, tessellation, handing the buffers to the device) is
  0.8 to 1.1 ms of the 16.7 ms. The software fill of the plot's 17,000 vertices takes 40 ms
  (residual-like decay, 25 frames per second) to 107 ms (a full-height oscillation, 9 frames
  per second) on this CPU rasteriser, so the 60 frames per second limit cannot be shown here.
  On a GPU that fill is a fraction of a millisecond. MON-10.1 stays In progress until the
  number is read on the reference machine.

## Peaks after thinning (MON-10.2)

`plot_series::tests::test_mon_10_2_no_peak_is_hidden_by_thinning`: a 5-million-point noisy
history with 2,000 sharp peaks and troughs; after thinning to the plot's 2,000 points none is
hidden (each is shown, or a larger one on its side stands within one thinning bucket of it),
and the plotted line's maximum and minimum are the history's own. Also for the re-thinned last
quarter. 0 hidden.

## One-hour run, 20 variables (MON-09)

`gui::tests::test_mon_09_one_hour_run_with_20_variables_cpu_and_memory`, opt-in
(`ORION_REAL_MON09=1 cargo test --release -p app --lib -- --ignored test_mon_09_one_hour`;
`ORION_MON09_SECONDS` shortens it). The monitoring view with 20 plotted variables is drawn
and tessellated at the pace a live run repaints, while a stub run adds about 5 iterations a
second. CPU time and resident memory are read from `/proc/self` every minute. This measures
ORION's own work (frame logic and egui tessellation); GPU command submission on Windows is
not part of it (**Substitute**).

**Result (3,600 s, 20 variables, 11,992 iterations):** 3.25 percent of one core (limit 5),
resident memory 32 MB at the start of the run, 140 MB at its end and at its peak (limit 200),
frame 12 ms at the end. The repaint pace (`live_repaint_interval`, 30 times the frame cost)
kept the CPU share constant at 3.2 to 3.3 percent as the history grew.

**Limit to know about:** memory grows about 9 KB per iteration (about 4.6 KB for each residual
sample's two 20-entry maps, 2.6 KB for the 22 log lines each iteration prints, the rest is
plot caches). The 200 MB limit is therefore reached near 22,000 iterations. A stress run at
about 13 iterations a second (7 KB per iteration then) was at 130 MB after 11,000 iterations.
A run that adds more than about 6 iterations a second with 20 variables for a whole hour would
pass 200 MB. A compact sample (shared field names, values in one array) and a log kept on
disk past the last few megabytes would fix it; neither is built.

