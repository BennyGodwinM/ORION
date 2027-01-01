# Importing an OpenFOAM case (PRJ-06)

**File > Import OpenFOAM Case…** (also in the command palette) asks for the case folder, then
for the folder the new project goes in. From a terminal:

```
orion import-case <CASE> --into <DIR> [--name NAME]
```

## What happens

The case folder is copied into the project's case folder (`<name>.case`). The source folder is
only read. Left out: `processor<N>` folders and symbolic links. If the case has `0.orig` and no
`0`, `0` is made from `0.orig`.

| Part | Read from | Goes to |
| --- | --- | --- |
| Geometry | STL or OBJ (also `.gz`) in `constant/triSurface` or `constant/geometry` | Geometry, one patch per surface file |
| Mesh | `constant/polyMesh` | The project's mesh and its boundary patches |
| Settings | `system/controlDict`, `fvSchemes`, `fvSolution`, `constant/` transport and turbulence properties, `0/` fields | Case Setup: solver, turbulence model, viscosity, inflow, turbulence intensity and length, run controls, schemes, patch roles |

The window that opens says which of the three parts were found, and what was kept as it is.

## Keeping the case as it was

The imported files stay as they were, so **Run** solves the case as it was. They are also kept
as hand edits in Case Setup: **Write case** writes your files, not ones made from the Case Setup
values. To use the values for a file, open **Generated files** and choose **Revert to
generated**. `controlDict` is different: **Write case** updates its end time, write interval and
solver entries from Case Setup.

## Limits

- Surfaces that only an `Allrun` script copies into the case (the motorBike tutorial's
  `motorBike.obj.gz`) are not there until that step has run. Run it, then import.
- Without `constant/polyMesh` the mesh counts as not found. **Mesh** on the Mesh tab writes
  ORION's own dictionaries over the case's `blockMeshDict` and `snappyHexMeshDict`.
- Case Setup opens after **Check mesh only** on the Mesh tab.
- `#calc` and other code in a dictionary is not evaluated when values are read.
