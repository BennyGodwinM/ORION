# Windows acceptance run, 31 December 2026

First run of the Windows-only checks on a real Windows PC.

## Machine and builds

- ASUS ROG Zephyrus G15: Ryzen 9 6900HS (8 cores), 39 GB RAM, NVMe SSD, NVIDIA RTX 3070 Ti
  Laptop GPU, Windows 11 build 26300. No WSL2 and no OpenFOAM.
- It is taken as the reference machine of `implementation-plan.md` §1.3 for checks that need no
  solver. It has more memory than that definition (16 GB) and no WSL2.
- Installer checks and timings: the `orion-installer` artifact of the Windows installer workflow
  (run 51548336991), whose source tree equals `develop` at 12fb76d7. SHA-256 sums matched.
- Tests and GPU checks: `develop` at 12fb76d7 built on the PC (gnullvm toolchain, rust-lld). `develop`
  then moved to dca9d83d while this run was being written up; it was merged in, the BAS-08
  checks above ran on the merged tree, and so did the suite again (see below).

## Results

| Check | Limit | Measured | Result |
|-------|-------|----------|--------|
| ARC-01.1 dependency scan of the installed folder | 0 forbidden components | 0 in 761 files | Pass |
| ARC-02.1, UIX-38.2 installed size | under 300 MB | 66.65 MB | Pass |
| UIX-38.1 wiki, hover summaries, icons, fonts | 60 MB or less | 1.40 MB | Pass |
| VER-08 per-user install and uninstall | projects kept, no program files left | 14 of 14 project files unchanged; program folder, Start menu shortcut and uninstall entry gone; `%APPDATA%\ORION` kept | Pass |
| ARC-03.1 start to first drawn frame, 20 starts | median under 2.0 s | 2.22 s (2.09 to 2.67 s). These are warm starts; a cold start would be slower | **Fail** |
| ARC-04.1 5,006,456 triangles, 1920 x 1080 | 30 frames per second or more | 263 to 299 (GPU test, with the window's device limits) | Pass in the test; not yet seen on screen |
| ARC-09.1 working set after 10 idle minutes | 250 MB or less | 202 MB with a small pipe project. Just after opening: 745 MB with 3 million triangles, 1.1 GB with 5 million | Open (project size) |
| MON-10.1 5-million-point history | 60 frames per second or more | 807 to 1,123 (2 runs) | Pass |
| MON-20.2 10-million-cell view | 30 frames per second or more | 1,965 (full), 3,907 (low quality) | Pass |
| GEO-16 10-million-triangle STL | load under 20 s, frames 33 ms | load 5.8 s, median frame 2.2 ms of the app's own work | Pass |
| GEO-14.1 clip plane on 5,242,880 triangles | 16.7 ms | 2.2 ms mean CPU part | Pass (CPU part) |
| BAS-08.1 `frame_time_audit`, release build: 1M-triangle import, meshing, solving | under 50 ms | slowest 22, 4 and 16 ms (3 runs) | Pass at this size |
| BAS-08.1 slowest frame while a 10-million-triangle view is prepared (GEO-16 run) | under 50 ms | 92 to 133 ms (5 runs) | **Fail** |
| REL-04 frames while a 752 MB project autosaves | under 50 ms | 12.8 ms | Pass |
| PRJ-03 2 GB case branch | under 10 s | 0.02 s (hard links) | Pass |
| VER-04 1,000 editing kills (Windows process stop) | whole project every time | 1,000 of 1,000; worst loss 79 ms | Pass |

The whole test suite passed on the PC with the fix below, on the tree with `develop` dca9d83d
merged in: 3,071 tests, 225 ignored (they need WSL2, Linux tools or an explicit opt-in). The
licence and font checks ran without `CARGO_ENCODED_RUSTFLAGS`, which `cargo metadata` rejects.
Two screen tests (`test_s05_frames_after_load_do_no_file_io_or_recomputation` and
`test_tor_05_vvxfhwy_force_breakdown_lists_every_patch_and_total_matching_forces_output`) have
each failed in one full run and passed in another and five times alone: they are timing-sensitive.
The UIX-15, 16, 23, 24 and 25 tests are part of the suite and passed; their 200 % text size and
theme reports are simulated, not the real Windows settings.

## Measured again after the startup and import fixes

`develop` 321ba61b (PR 652 and 653 merged), release builds made on the PC. "Before" is
`develop` 938ccf63, just before them, built the same way. The installer artifact is the one from
the first run (tree of 12fb76d7). In each series the builds were started in turn, after one
warm-up start each; all starts are warm.

| Start to first drawn frame, 20 starts each | Median | Range |
|--------------------------------------------|--------|-------|
| Series A: before, local build | 1.88 s | 1.80 to 1.92 s |
| Series A: after, local build | **1.69 s** | 1.65 to 1.73 s |
| Series B: installer build, 12fb76d7 | 1.95 s | 1.87 to 2.00 s |
| Series B: before, local build | 1.89 s | 1.83 to 1.94 s |
| Series B: after, local build | **1.72 s** | 1.59 to 1.78 s |

- ARC-03: asking for Direct3D 12 only saves about 0.18 s, and the fixed local build is under
  2.0 s. The row stays In progress: the requirement says cold starts, and the installer build of
  321ba61b was not made or timed (the installer workflow takes about 100 Windows minutes).
- The 2.22 s recorded above did not repeat: the same installer build measured 1.95 s in
  series B. The cause is not known; the first series may have run on a busier PC.
- Direct3D 12: by default the process loads `d3d12.dll` and no `vulkan-1.dll`. With
  `WGPU_BACKEND=vulkan` it loads Vulkan. The 3-million-triangle (743 MB) and 5-million-triangle
  (1.1 GB) projects opened under Direct3D 12 and stayed responsive. The restart with Vulkan or
  OpenGL for a computer without Direct3D 12 was not exercised.

| BAS-08.1, release build with debug assertions | Limit | Measured | Result |
|------------------------------------------------|-------|----------|--------|
| `frame_time_audit`: 1M-triangle import, meshing, solving (3 runs) | under 50 ms | slowest 18, 4 and 14 ms | Pass at this size |
| `test_geo_16_ten_million_...`, 20 runs | under 50 ms | 22 to 27 ms in 15 runs; 54, 54, 56, 64 and 69 ms in 5 | **Fail** |

The GEO-16 opt-in test now fails above 50 ms, so it fails about one run in four on this PC. Import
took 5.1 to 5.5 s in the first five runs.

## Fault found: large surfaces ended the program (ARC-04)

The installed build exited with code 101 as soon as it drew a 3-million-triangle surface:
`wgpu error: Validation Error ... Buffer size 324135000 is greater than the maximum buffer size
(268435456)`. A 2-million-triangle surface was fine. eframe's default device limit is 256 MiB,
which holds about 2.4 million triangles. The next start showed the Recover Project prompt.

Fixed: the window's device now allows the adapter's largest buffer, and the one upload point
draws an even sample if a card is still too small. The fixed build opened 3-million and
5-million-triangle projects and kept running. The GEO-16 test could not see this because it
draws no GPU buffer; the GPU probe now uses the window's own limits.

## Screen click-through (1 January)

Done on the release build of `develop` 321ba61b with the owner's approval of screen control, on a
2560 x 1440 monitor at 100 percent scaling, with the 4,999,122-triangle test project.

| Seen | Result |
|---|---|
| ARC-04: the 5-million-triangle model in the 3D view | Drawn, and turns when dragged. The frame rate comes from the GPU test above. |
| BAS-15: clipped controls, window sized as a maximised 1920 x 1080 one | None on Geometry, Mesh, Run & Monitor, Post-Processing and History & Trust; long columns scroll. Case Setup needs a mesh, so it was not opened. |
| BAS-15: 4K at 200 percent | Not checked. It needs that monitor, or a change to the PC's scaling. |
| BAS-16: a PC with no OpenFOAM | ORION shows the "Set up OpenFOAM" guide with the WSL2 and OpenFOAM steps. The tutorial was not run. |

### Screen by screen

| Screen | What it showed | Now |
|---|---|---|
| First start | A short tour, then the "Set up OpenFOAM" guide. The guide also appears a few seconds after a project opens, and takes the keyboard. | Unchanged: it is how BAS-16 is meant to work. Whether it should wait until meshing or solving is asked for is the owner's choice. |
| Geometry | The 5-million-triangle model draws and rotates. The top-view selection square is solid white for a dense surface. | The sampled points are drawn dimmed. Not looked at on screen again. |
| Log panel | Program debug text: `window minimized: Some(false)` and `first-start check: Wsl2 missing`. | Reads `window minimized: no` and `first-start check: WSL2 not found`. |
| Mesh | Only looking at the tab marked a saved project as changed. The first visit stopped the window for 1.5 s. | No longer marked. The 3D view's picking data is built on its own thread. |
| Case Setup | The tab read "complete" but was dimmed, with no reason given. This test project has a case set up and no mesh. | Hovering now says why it is locked. The word "complete" is unchanged. Ctrl+3 still does nothing on a locked tab. |
| Run & Monitor, Post-Processing, History & Trust | No clipped controls; long columns scroll. | Unchanged. |

The Mesh tab's "Estimated mesh: about 2 cells before layers" looked too small for 4 base cells. It
was not checked; the test surface is flat, so it may be right.

### Opening a large project (BAS-08)

Opening the 5-million-triangle project (264 MB) stopped the window for 5.1 to 5.5 s: the file is
read twice, 1.9 s for the check that backs up an older format and 3.2 s to load it. A project file
of 2 MiB or more is now read on its own thread, with an "Opening project" box. Same PC, release
build, 8 runs:

| | Before | After |
|---|---|---|
| Slowest frame from Open to the model showing and 300 frames after | 5.1 to 5.3 s | 23 to 24 ms |
| Time until the model shows | 5.1 to 5.3 s | 5.1 to 5.2 s |

First visit to the Mesh tab, 6 runs: slowest frame 56 to 59 ms (was 1.5 s); picking works about
1.6 s after the visit.
## The remaining slow frame in the 10-million-triangle import (1 January)

The first frame after an import wrote the CAD-file link beside the project on the UI thread.
The write is flushed to the disk, which waits behind other disk writes: marks around it showed
37 to 40 ms in slow runs and 747 ms in the first run after a build. It now runs on its own thread.

After the change, on the same test:

| Runs | Conditions | Slowest frame while the 3D view was prepared |
|---|---|---|
| 20 | PC otherwise idle (other builds present at the start of 3) | 19 to 24 ms, all 20 |
| 20 | Another project's builds running | 21 to 29 ms in 18; 109 and 113 ms in the other 2 |

The `frame_time_audit` on the same build: 19 ms importing 1M triangles, 3 ms meshing, 14 ms
solving. The two long frames under load are not explained. Marks in further loaded runs put long
gaps in different places each time, including the model tree, which asks the disk whether the case
has been written on every frame. That is the first place to look if they show up on an idle PC.

## Cold starts (ARC-03, 1 January)

"Cold" here means a cleared Windows file cache, not a restart of the PC. The owner accepted that.
Before each start a script run with administrator rights emptied the system cache's working set,
wrote out changed pages and dropped the standby list (24 GB before the first start, 0 to 2 MB
after each); it does nothing else. ORION then started without administrator rights. Libraries that
running programs hold in memory stay there, which a restart would not keep. The time is from
process start to the first frame drawn in a 1024 x 768 window, not minimized. An ordinary (warm)
start followed each cold one for comparison. No other build was running.

| Build | Median cold start | Range | Starts over 2.0 s | Median warm start |
|---|---|---|---|---|
| `develop` 373bc343 | 2.20 s | 1.85 to 4.16 s | 14 of 20 | 1.99 s |
| 373bc343 with the fix below | **0.91 s** | 0.64 to 1.06 s | 0 of 20 | 0.47 s |

The cause: every start built the command-line help, and removing requirement codes from each of
its several hundred texts compiled the same nine patterns again each time. `orion --version` took
1.4 to 2.0 s, nearly all of it there, against 70 to 150 ms for a minimal program on the same PC.
With the patterns compiled once it takes about 0.1 s. The first series also slowed partway (warm
starts went from about 1.6 s to over 2 s); why is not known.

The installer build was not timed.
## Not done

- BAS-15 at 4K and 200 percent scaling, and the Case Setup tab.
- Anything that needs WSL2 and OpenFOAM: real solver runs, BAS-16's tutorial, REL-06 solving.
- MIL-15.1: the per-user install needed no elevation, but no file-system monitor ran.
- ARC-03 follow-up: forcing the DirectX 12 backend (`WGPU_BACKEND=dx12`) measured about 1.93 s
  against 2.22 s by default (7 starts each). Choosing the backend in the code is a possible fix.

## Reproducing on a PC without Visual Studio

Link with rust-lld, the self-contained CRT and the MinGW import libraries copied from the
`stable-x86_64-pc-windows-gnu` toolchain (`CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER`,
`CARGO_ENCODED_RUSTFLAGS`). No resource compiler is there, so the library test program has no
manifest and fails to load (`STATUS_ENTRYPOINT_NOT_FOUND`) until a Common-Controls 6 manifest
file is put beside it. GPU checks: `ORION_REAL_GPU=1`, release build with
`debug-assertions=true` (the test code needs it), filters `_gpu_` and `arc_04`.
