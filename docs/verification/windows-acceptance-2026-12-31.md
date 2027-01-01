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

## Fault found: large surfaces ended the program (ARC-04)

The installed build exited with code 101 as soon as it drew a 3-million-triangle surface:
`wgpu error: Validation Error ... Buffer size 324135000 is greater than the maximum buffer size
(268435456)`. A 2-million-triangle surface was fine. eframe's default device limit is 256 MiB,
which holds about 2.4 million triangles. The next start showed the Recover Project prompt.

Fixed: the window's device now allows the adapter's largest buffer, and the one upload point
draws an even sample if a card is still too small. The fixed build opened 3-million and
5-million-triangle projects and kept running. The GEO-16 test could not see this because it
draws no GPU buffer; the GPU probe now uses the window's own limits.

## Not done

- Clicking through the screens (BAS-15 at real 100 % and 200 % scaling, BAS-16, UIX-15 with the
  file dialog, seeing the large surface): needs the PC's owner to allow screen control.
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
