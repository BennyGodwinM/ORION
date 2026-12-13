# Real-solver validation — Epic wrFr73e (mesh resolution, issue #55)

Date: 2026-11-22. Backend: real WSL2 `Ubuntu`, OpenFOAM v2406
(`/usr/lib/openfoam/openfoam2406/etc/bashrc`) and OpenFOAM 11 (`/opt/openfoam11/etc/bashrc`).
Case: the wing box reference case (`docs/requirements/fixtures/wing-box.md`), written by
ORION's own `case_writer::write_case` and run by its own `runner::run_mesh_sequence`. Nothing
is mocked.

Suite: `crates/meshing/tests/real_solver_wing_box.rs`

```text
cargo test -p meshing --test real_solver_wing_box -- --ignored --test-threads=1 --nocapture
```

Scratch cases: `target/real-solver/<version>/<test>/` (each keeps its `orion-mesh.log`).

## Results

| Test | TOR | v2406 | OpenFOAM 11 |
|---|---|---|---|
| Base 250 mm, `wing` 5/5, castellated (`snap false; addLayers false;`, `writeFlags (scalarLevels)`) | TOR-02-lPT1Yub, TOR-02-92ZLqEt | PASS. Background 124 × 81 × 81. Castellated mesh 872,818 cells. All 10,352 cells that own `wing` faces are at `cellLevel` 5, with edges within 1% of 7.8125 / 7.7546 / 7.7932 mm. | PASS (identical counts) |
| Geometry-derived defaults (base 500 mm, `wing` 6/6), castellated | TOR-02-uCWaKpo | PASS. All 10,968 `wing` cells are at level 6 or above; largest edge 7.8130 mm (≤ 10 mm). | PASS (identical) |
| Full pipeline, 4 cores (blockMesh, decomposePar, `snappyHexMesh -parallel` with layers, reconstruct, `checkMesh -allGeometry`), base 250 mm / `wing` 5/5 | `wing` has faces; Named patches passes (TOR-02-EioUsOx); layer report populated | PASS. Boundary `domain=53298`, `wing=10352`. Named patches passes. Layer report for `wing`: 10,352 faces, 2.61 average layers, 85.6% of requested thickness. | PASS. Boundary `domain=53298`, `wing=10352`. Named patches passes. Layer report for `wing`: 10,352 faces, 2.92 average layers, 97% of requested thickness. |
| Zones: base 250 mm, `wing` 0/0, box L2 / sphere L3 / cylinder L2 / closed-surface cube L1, plus an S-01 box (centre (500, 50, 100) mm, half-extents (1500, 1000, 1000) mm) at L3, castellated | TOR-02-MJCfHfs, TOR-02-5mrbAla | PASS. 1,444,392 cells. Every cell whose centre lies in a zone is at that zone's level, with edges within 1% of achieved ÷ 2^level: box 31,744 cells, sphere 135,782, cylinder 16,160, cube 3,840, S-01 box 392,448. All 795,504 cells more than 1000 mm from every zone and the wing are at level 0, at the achieved base size. | PASS (identical) |
| Base 20000 mm, `wing` 0/0, full pipeline | TOR-02-EioUsOx | PASS. Boundary `domain=24`, no `wing`. Named patches fails with the TOR's exact text. | PASS (identical) |

## Defects found by this validation and fixed in this epic

1. **The default resolution lost a thin body.** With only surface refinement, snappyHexMesh at
   a 500 mm base marked 12 cells at the first level, then 0 at the next. The children's
   centre-to-centre segments missed the 100 mm wing, and refinement stopped with no `wing`
   patch. `case_writer` now writes a graded distance shell on the geometry surface: one
   parent-cell size per level, up to the surface-wide Min level. The levels the user set are
   unchanged.
2. **The derived defaults had Min = Max − 1.** snappyHexMesh applies Max only at sharp features,
   so the wing's flat faces would have been at 500 ÷ 32 = 15.6 mm, over the requirement's 10 mm.
   The derived Min now equals Max.
3. **OpenFOAM 11's `reconstructParMesh` is a stub.** It prints "has been superseded … by
   reconstructPar" and exits 0 without reconstructing, so `constant/polyMesh` kept the blockMesh
   background (`domain=53298`, no `wing`) and checkMesh checked an empty box. This is the
   OpenFOAM 11 side of issue #55. The runner now chooses the program from the installation's
   version (Epic 5VCJdAl's `OpenFoamVersion`): `reconstructPar -constant` on OpenFOAM 11,
   `reconstructParMesh -constant` on v2406.
4. **The layer report was empty on v2406.** v2406 prints the layer summary with `target` and
   `mesh` layer columns and a `target mesh [m] [%]` units line. The parser stopped before the
   rows, which is why issue #55's log said "No layer-addition summary in the snappyHexMesh log".
   It now reads both layouts.

5. **Re-mesh always failed on the real backend.** Both bugs below predate this epic but blocked
   its on-screen check:
   - decomposePar refused a case that was already decomposed ("use the -force option"). The
     runner now passes `-force`.
   - `snappyHexMesh -overwrite` left `cellLevel`/`pointLevel` in `constant/polyMesh`, and the next
     run aborted with "Number of cells in mesh … does not equal size of cellLevel". The runner
     now clears `constant/polyMesh` and `processor<N>` before blockMesh (`clear_previous_mesh`).
6. **Seen on screen.** The Mesh Workspace showed "project unit" until a run had started. It now
   takes the project's unit every frame. In the Populated state there was no way to mesh again
   after editing the resolution; a "Re-mesh" button now does that.

## On-screen check (release build, real v2406, 7 cores)

The app ran with `TEMP`/`TMP` set to a private scratch folder, so its default case folder was
not the shared `%TEMP%\orion-case`. Steps: New Project "Wing Box 55" (mm); import
`wing-box-1000x100x200mm.stl` (12 triangles, 0 open-edge loops); box-select all 12 faces and
name them `wing`; material point (-5000, 50, 100) mm; open the Mesh tab.

| TOR | Result | Observed |
|---|---|---|
| TOR-02-uCWaKpo | PASS | "Base cell size (mm) 500" and `wing` "Min level 6 / Max level 6", each labelled "Derived from the geometry (default)" (`wrFr73e-s02-resolution-defaults.jpg`). Mesh with no change: `wing` 10,968 faces; Named patches passes. |
| TOR-02-92ZLqEt | PASS | "Achieved background cell size: 500.0 mm along X, 490.2 mm along Y, 492.7 mm along Z". After editing to 20000: 15500.0 / 10050.0 / 10100.0 mm. |
| Layer report | PASS | Layer Coverage: `wing`, 10,968 faces, 2.64 average layers, 85.4% (`wrFr73e-s02-mesh-check-v2406-defaults.jpg`). |
| TOR-02-EioUsOx / TOR-02-JUj2d4X | PASS | Base 20000 mm and `wing` 0/0, then Re-mesh. Named patches: 1, Fail, with "Patch 'wing' has 0 faces: the mesh does not resolve this surface. Reduce the base cell size or raise the refinement level for 'wing' on the Mesh Workspace (S-02), then mesh again." No "Override…". "Case Setup stays locked until every named patch has faces in the mesh." The Case Setup tab is greyed out (`wrFr73e-s02-named-patches-fail-no-override.jpg`). |
| Persistence | PASS | Closing and relaunching restored the project, the Mesh tab, and the edited resolution (20000 mm, levels 0). |

The defaults mesh also fails "Other checkMesh checks" (concave cells under `-allGeometry`), so
"Override…" is offered there. That is issue #81.

## Found, not fixed here (follow-ups)

- **A core count of 1 breaks meshing.** The runner always runs
  `mpirun -np <n> snappyHexMesh -parallel`, and v2406 aborts with "attempt to run parallel on 1
  processor". The app accepts 1 as a core count (TOR-02-beIdTso). Issue #82.
- **"Add Refinement Box" on S-01 holds no fluid cells.** It makes a box exactly the size of the
  body's bounds, so on a closed body every cell inside it is removed. TOR-02-5mrbAla's level is
  applied (the dict is correct), but the box refines nothing that remains in the mesh. The
  validation used a larger S-01-style box. Issue #83.
- **The quality gate fails on every real mesh here.** Issue #81. On both versions, the
  `checkMesh -allGeometry` concave-cells check flags snappyHexMesh's refinement-transition
  cells: 5,716 of them in a purely castellated mesh. Plain `checkMesh` reports "Mesh OK" for
  every mesh here.
- **TOR-02-lPT1Yub's wording.** Its Then names "snappyHexMesh -writeLevel". Neither version has
  that option; both write the same `cellLevel` field with the `writeFlags (scalarLevels)`
  snappyHexMeshDict entry. The measured quantity is unchanged (reword candidate:
  `/peak-workflow:capture-requirements TOR-02-lPT1Yub`).

## Headless meshing (PR #86 review)

Suite: `crates/app/tests/real_headless_mesh.rs` (`cargo test -p app --test real_headless_mesh -- --ignored --test-threads=1 --nocapture`), running `cli::headless_mesh` on the wing box written by `write_case`. 3/3 pass on v2406 and OpenFOAM 11 (520 s).

| Case | v2406 | OpenFOAM 11 |
|---|---|---|
| Base 250 mm, `wing` 5/5 | `wing` 10,352 faces; Named patches passes; the gate fails only on "Other checkMesh checks" (2 failed, the concave cells of issue #81) | `wing` 10,352 faces; Named patches passes; "Other checkMesh checks" (1 failed, issue #81) |
| Base 20000 mm, `wing` 0/0 | Fails with "the mesh failed the quality check 'Named patches' (see mesh.log): Patch 'wing' has 0 faces: …" | Same |
| The same case with the SI marker removed (a case the app did not write) | Meshes and passes the gate; no Named patches check | Same |
