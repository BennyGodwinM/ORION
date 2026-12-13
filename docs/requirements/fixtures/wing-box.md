# Reference case: the wing box

Shared geometry for the Mesh Resolution and Refinement Zones requirements in
`02-meshing.feature.md`. A requirement that says "the wing box reference case" means exactly
this setup, unless its Given changes one value.

| Item | Value |
|---|---|
| Geometry | A closed, watertight box from corner (0, 0, 0) mm to corner (1000, 100, 200) mm, as an STL in millimetres. It has 12 triangles. |
| Chord axis | X. The chord (the bounding-box X extent) is 1000 mm. |
| Named patch | `wing`, covering every face of the box. |
| Domain | 10 chords upstream and 20 chords downstream (Geometry Workspace S-01). That gives a domain box from (-10000, -10000, -10000) mm to (21000, 10100, 10200) mm. The domain lengths are 31000 mm along X, 20100 mm along Y, and 20200 mm along Z. |
| Material point | (-5000, 50, 100) mm. It is inside the domain and outside the box. |
| `nCellsBetweenLevels` | 3 |

**How the background cell count is set.** On each axis, the count is the domain length divided
by the base cell size, rounded up. The achieved background cell size on that axis is the domain
length divided by that count. For a base cell size of 250 mm:

| Axis | Domain length | Cells | Achieved cell size |
|---|---|---|---|
| X | 31000 mm | 124 | 250.000 mm |
| Y | 20100 mm | 81 | 248.148 mm |
| Z | 20200 mm | 81 | 249.383 mm |

**How cell size at a surface is measured.** Snapping moves the vertices of surface cells by up
to about half a cell, so a cell's size at a surface is not measured from the final, snapped
mesh. It is measured on the castellated mesh, before snapping, and from the `cellLevel` field
that `snappyHexMesh -writeLevel` writes. A cell at refinement level L has an edge length equal
to the achieved background cell size on that axis divided by 2^L.
