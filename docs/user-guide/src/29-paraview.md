---
title: "ParaView and VTK export"
---

# ParaView and VTK export {#sec:paraview}

ParaView is the open-source visualisation application most OpenFOAM users already know. ORION does not start it, link to it or include it. What ORION does is write files ParaView opens, so that you can carry a result or a mesh into it when you need more than the Post-Processing screen offers: several cut planes, animations through every written time, or publication images.

ParaView is a separate program, licensed under the BSD 3-Clause licence, and is not part of ORION. ORION is not approved or endorsed by Kitware, Inc. ParaView is a trademark of Kitware, Inc. You install and start it yourself, on Windows, and open the files below with **File > Open**.

::: note
ORION has no **Settings > ParaView** page, no **Open in ParaView** button and no live link to a running ParaView. Live results while a solver runs are shown on Run & Monitor and Post-Processing (Chapters 23 and 24).
:::

## Export a result {#sec:paraview-export}

**Post-Processing** writes the result you have open in these formats.

| Button | File | Opens in ParaView as |
|---|---|---|
| **Export CGNS…** | A `.cgns` file (filter `CGNS mesh`) holding the mesh, the fields of the open result at the cell centres and the export stamp. | One unstructured zone; `U` arrives as one vector array. |
| **Export VTK…** | A `.vtu` file (filter `VTK unstructured grid (ParaView)`) holding the mesh and the fields of the open result. | An unstructured grid with `p`, `U` and the other fields. |
| **Export cell values…** | A CSV file with one row per cell. | A table; use **Table To Points** to turn it into points. |
| **Export line (CSV)…** | The values along the line you probed. | A table. |
| **Export image (PNG)…** | The 3D view as a picture. | Not needed in ParaView. |

: Exports from Post-Processing. {#tbl:paraview-files}

### Procedure: open a result in ParaView

1. Open the run on **Post-Processing**.
2. Click **Export VTK…**, choose a folder and a name, and click **Save**.
3. Start ParaView, choose **File > Open**, pick the `.vtu` file and click **Apply**.

**Expected result.** The grid appears with its fields in the **Coloring** list. A large export runs in the background with a progress bar and a **Cancel** button, and the screen stays usable.

## Export the mesh {#sec:paraview-mesh}

On the **Mesh** screen, the check box **Write the mesh for ParaView (foamToVTK)** adds a step to meshing. After the mesh passes checkMesh, ORION runs `foamToVTK -time constant -no-fields` in the case. The mesh report then shows a line such as `ParaView file: VTK/case_0.vtm (12225 cells, the same as the mesh)`. The `VTK` folder is inside the case folder, `<project>.case`. If the cell count differs from the mesh, the line says `Mesh again to …`. Meshing again deletes the old `VTK` folder first.

Open `case_0.vtm` in ParaView to see the mesh and its patches as separate blocks.

## Compare two runs

The command-line `orion compare --out <FILE>` writes a VTK file that holds the difference of each field between two runs as `<field>_diff` (@sec:headless). Open it in ParaView and colour by `p_diff` or `U_diff`.

## Other file formats

CGNS export, which some other tools expect, is not built (Chapter 54). The OpenFOAM case folder itself can also be opened in ParaView through its `.foam` file, which you create with `touch case.foam`, or through `paraFoam` in WSL2. ORION does not manage that route.

## Troubleshooting {#sec:paraview-troubleshooting}

| Symptom | What to do |
|---|---|
| **Export VTK…** is greyed out | Another export is still running. Wait for its progress bar to finish, or click **Cancel**. |
| ParaView shows an empty scene | Click **Apply** in the Properties panel after opening the file. |
| The mesh file is missing | Turn on **Write the mesh for ParaView (foamToVTK)** on the Mesh screen and mesh again. |
| The `VTK` folder has an old mesh | Mesh again; the old folder is replaced. |

: Problems and what to do. {#tbl:paraview-troubleshooting}
