# Example 2: Quick start, a box in a wind tunnel

The geometry for chapter 3 of the user guide ("Quick start: from an STL file to a residual plot"),
and the numbers a correct run gives. Follow the chapter, or watch the video
`orion-quickstart.mp4` (about 3.5 minutes) and do the same clicks.

`wing-box.stl` is a box 1000 mm long in the flow direction, 100 mm high and 200 mm wide, as 12
triangles in millimetres. It has no ORION project file on purpose: creating the project is step 2 of
the tutorial.

## The settings, in one place

| Screen | Setting | Value |
|---|---|---|
| New Project | Name, units | `Quickstart`, mm |
| Geometry | Patch name for all 12 faces | `wing` (type Wall) |
| Geometry | Material point X, Y, Z (mm) | -5000, 50, 100 |
| Mesh | Surface refinement, wing min and max level | 4 and 4 (the default 6 gives a much larger mesh) |
| Case Setup | Solver family | Steady incompressible RANS (simpleFoam), kEpsilon, wall functions |
| Case Setup | Inlet velocity, turbulence intensity | 20 m/s, 1 % |
| Case Setup | Monitor forces and moments | on; moment centre 500, 50, 100 mm; density 1.225; reference length 1000 mm; reference area 20000 mm2 |
| Run & Monitor | Stop on monitored quantity | Cd, tolerance 1 %, window 50 iterations |

## What you should see

These come from a real run (OpenFOAM v2406, 3 cores). Small differences are normal: the parallel
mesher does not give exactly the same cell count each time.

| Check | Expected |
|---|---|
| Geometry import | `wing-box.stl · 12 triangles`, `0 open-edge loops` |
| Mesh | about 113,660 cells (113,664 and 113,657 were seen), 11 of 11 quality checks pass; "Concave cells" shows as an advisory, which is normal for snappyHexMesh |
| Case Setup | `Case written — no manual dictionary edit required.` |
| Run | converges after 85 to 90 iterations (stop rule met), about 15 seconds on 3 cores |
| Post-Processing | `Run 1 · Converged at iteration 85` (or 90) |
| Field ranges at the end | p about -191 to 174 m2/s2, speed 1.9 to 25.4 m/s |
| Force Breakdown (body axes) | drag about 5.2 N, lift about 0 (the box is symmetric about the flow), pitching moment about 0.0006 N m |
| History & Trust | 17 or more recorded changes, starting with the geometry import |

The drag coefficient on this coarse mesh is not an engineering answer; the point of the example is the
workflow and the checks along the way.

If your run does not converge, or the numbers differ by more than a few percent, check that the
material point is in the air (the mesher refuses it otherwise) and that wing min and max level are both 4.
