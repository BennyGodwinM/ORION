# Bill of materials (INT-01)

INT-01: the core workflow (geometry, meshing, case setup, solving, post-processing) uses only
open-source tools. This file lists each tool ORION drives or links, with its licence.
`cargo test -p spec-check --test bill_of_materials` checks the Rust part against the real
dependency graph (`cargo metadata`), so a dependency under a licence not listed here fails it.

## External tools (run as separate processes, not linked)

| Tool | Used for | Licence |
| --- | --- | --- |
| OpenFOAM v2406 (ESI-OpenCFD) | blockMesh, snappyHexMesh, checkMesh, decomposePar/reconstructPar, simpleFoam, foamToVTK | GPL-3.0-or-later |
| OpenFOAM 11 (The OpenFOAM Foundation) | the same programs (foamRun / incompressibleFluid) | GPL-3.0-or-later |
| Ubuntu under WSL2 | the Linux distribution OpenFOAM runs in | open-source components (GPL, MIT, BSD and others) |
| WSL2 (Windows Subsystem for Linux) | runs the Linux distribution on Windows | MIT (open-sourced by Microsoft in 2025); the WSL2 Linux kernel is GPL-2.0 |

OpenFOAM is GPL-licensed and is only driven as an external process; the About window shows its
notice (INT-20).

## C++ libraries

| Library | Use | Licence |
| --- | --- | --- |
| OpenCASCADE 7.8.1 | STEP import (GEO-02): read, tessellate, deviation check. Linked statically into the separate `orion-step.exe` helper only, never into `orion.exe`, so the LGPL part can be relinked on its own; source from the `occt-sys` crate | LGPL-2.1 with the OCCT exception |

## Planned C++ libraries (not linked by the current build)

| Library | Planned use | Licence |
| --- | --- | --- |
| VTK | mesh/field data and rendering interop | BSD-3-Clause |
| Gmsh | alternative surface/volume meshing | GPL-2.0-or-later |

## Output formats

| Format | Written by | Licence of the format/tool |
| --- | --- | --- |
| OpenFOAM case dictionaries and fields | ORION | open, plain text |
| VTK legacy files (ParaView-compatible) | ORION's own writer; OpenFOAM's foamToVTK | open format (VTK, BSD-3-Clause; ParaView, BSD-3-Clause) |

## Rust crates (linked into the shipped build)

Every crate ORION depends on carries one of these open-source licences (an expression such
as `MIT OR Apache-2.0` lists alternatives; each identifier in it must be here):

| SPDX identifier | Licence |
| --- | --- |
| `0BSD` | BSD Zero Clause |
| `Apache-2.0` | Apache License 2.0 |
| `BSD-2-Clause` | BSD 2-Clause |
| `BSD-3-Clause` | BSD 3-Clause |
| `BSL-1.0` | Boost Software License 1.0 |
| `CC0-1.0` | Creative Commons Zero 1.0 |
| `ISC` | ISC |
| `LGPL-2.1` | GNU LGPL 2.1 (`occt-sys`, the OpenCASCADE source built into the `orion-step` helper only) |
| `LGPL-2.1-or-later` | GNU LGPL 2.1 or later (only offered as an alternative to MIT/Apache) |
| `LLVM-exception` | LLVM exception to Apache-2.0 |
| `LicenseRef-UFL-1.0` | Ubuntu Font Licence 1.0 (egui's bundled font) |
| `MIT` | MIT |
| `MPL-2.0` | Mozilla Public License 2.0 |
| `OFL-1.1` | SIL Open Font License 1.1 (egui's bundled fonts) |
| `Unicode-3.0` | Unicode License v3 |
| `Unlicense` | The Unlicense |
| `Zlib` | zlib |

No closed-source tool or library is needed to complete the pitzDaily workflow.

### Per-library list in the About window (INT-19)

Help > About lists every crate the shipped build uses (normal dependencies of the `app` package
on x86_64-pc-windows-msvc), with its version and licence expression. The list is
`crates/app/src/third_party_licences.txt`, compiled into the app. `cargo test -p spec-check
--test third_party_licences` rebuilds it from `cargo metadata` and fails when the file is out
of date; regenerate it with `ORION_UPDATE_LICENCES=1 cargo test -p spec-check --test
third_party_licences` (on a non-Windows machine, run `cargo fetch` first). INT-19 also asks
for a reviewer to approve the list. Benny approved it on 1 January 2027.
