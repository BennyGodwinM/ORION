---
title: Downloadable examples and video tutorials
summary: Ready-made example projects to download and tutorial videos to follow along with.
status: DRAFT
---

This chapter is the home of the material you follow along with: complete example projects you can
download and open in ORION, and short videos that walk through the same steps as the worked examples
in this part of the guide.

::: note {title="What is real in this chapter"}
All three examples were run end to end, with real OpenFOAM v2406 and the real ORION program, before they were
published, and the numbers in each `README.md` are the numbers that run gave. The videos are real screen
recordings of ORION, but of the **Linux development build running in a virtual display**, because that is
where it could be recorded. The window frame, the file dialog and the font rendering therefore look
different from Windows. The ORION screens, the clicks and the results are the same. A Windows recording
will replace it when one is available.
:::

## The example pack

ORION's example pack holds two small cases for every solver type and every application. It is a
separate file from this guide, `orion-examples-<version>.7z`, offered with the installer as the
optional component **Example cases** and unpacked into the `examples` folder of the installation.
Every example has a step-by-step guide with the result to expect: see
[Example guides](39-example-guides.md).

## Downloadable examples

Each example is a ZIP file. Unzip it to a folder you can write to and read the `README.md` inside it
first: it lists every file, the settings, the expected results and the known limits.

| Example | Follows chapter | Download |
| --- | --- | --- |
| **Quick start: a box in a wind tunnel.** The 12-triangle STL file from the quick start, the settings to type in, and the results to expect (about 113,660 cells, converged at about iteration 85). About 2 KB. | [Quick start](03-quickstart.md) | [orion-example-quickstart.zip](https://bennygodwinm.github.io/ORION/static/downloads/orion-example-quickstart.zip) |
| **2D NACA 0012 lift polar.** A finished case with its 14,000-cell mesh, a five-angle sweep (0 to 8 degrees) that runs headless, and the verified polar (CL, CD, Cm) to compare with. About 0.9 MB. | [Example 2: NACA 0012](33-example-airfoil-2d-naca0012.md), [Reproducible headless study](37-example-reproducible-study-headless.md) | [orion-example-airfoil-polar.zip](https://bennygodwinm.github.io/ORION/static/downloads/orion-example-airfoil-polar.zip) |
| **Finite wing with sectional loads.** A half NACA 0012 wing (span 2 m, chord 1 m, 110,865 tetrahedra) as a Gmsh mesh, the setup as text, an angle-of-attack study of 0, 4 and 8 degrees that runs from the app, and the verified results: CL 0.0008, 0.257, 0.503 and the lift of 20 spanwise strips (`orion export-loads`). About 5 MB. | [Reproducible headless study](37-example-reproducible-study-headless.md) | [orion-example-finite-wing.zip](https://bennygodwinm.github.io/ORION/static/downloads/orion-example-finite-wing.zip) |

### Running the airfoil polar

On Windows, open PowerShell in the unzipped folder and run `.\run-example.ps1`. The script runs the sweep
with OpenFOAM v2406 in WSL2 and writes `polar\polar.csv`. Compare it with `expected\polar.csv`. The reference
run took about a minute. The numbers on the reference run were:

| Angle of attack (degrees) | CL | CD |
| --- | --- | --- |
| 0 | 0.0000 | 0.01479 |
| 2 | 0.2041 | 0.01275 |
| 4 | 0.4054 | 0.01359 |
| 6 | 0.5959 | 0.01713 |
| 8 | 0.7629 | 0.02270 |

A second run from the unzipped file gave the same CL, CD and Cm to every printed digit. Only the time
stamps and the case-input checksums in the file header differ.

Two things the example is honest about. The mesh is a coarse wall-function mesh, so the lift slope is 5 to 13 percent
below thin-airfoil theory and CD at 0 degrees is high; and the setup diverges at 10 degrees, so
the sweep stops at 8. The `README.md` in the ZIP explains both.

## Video tutorials

| Video | Follows chapter | Link |
| --- | --- | --- |
| **Quick start, start to finish** (about 3 minutes, with captions). Imports the STL, names the wing patch, places the material point, meshes, sets up the case, runs it with a stop on converged forces, and opens the field view and the force breakdown. | [Quick start](03-quickstart.md) | [orion-quickstart.mp4](https://bennygodwinm.github.io/ORION/static/downloads/orion-quickstart.mp4) (MP4, H.264) |
| **Finite wing, in the app** (about 3.5 minutes, with captions). Creates a project in metres, imports `wing.msh`, imports the setup, adds an alpha study of 0, 4 and 8 degrees, runs three cases at once, reads the study results, then exports the sectional loads in a terminal. | [Reproducible headless study](37-example-reproducible-study-headless.md) | [orion-finite-wing.mp4](https://bennygodwinm.github.io/ORION/static/downloads/orion-finite-wing.mp4) (MP4, H.264) |
| **Airfoil polar, in a terminal** (about 1.3 minutes, with captions). Runs the five-angle sweep with `orion --headless`, exports the polar and compares it with the verified numbers. It is a terminal video because the app cannot load this example's mesh yet. | [Example 2: NACA 0012](33-example-airfoil-2d-naca0012.md) | [orion-airfoil-polar.mp4](https://bennygodwinm.github.io/ORION/static/downloads/orion-airfoil-polar.mp4) (MP4, H.264) |

Long waits (meshing, solving, the study queue) are shown sped up with a visible "SPED UP" badge. Nothing else is cut or
sped up. The first frame of each video says it is the Linux build in a virtual display, and the airfoil video's last
frame says what the app cannot do for that example yet. Each video was checked frame by frame for text that is cut off
before it was published.

## Reporting a problem with an example

If an example does not open, or your numbers differ from the ones in its `README.md` by more than the
tolerance stated there, open an issue on the
[ORION repository](https://github.com/BennyGodwinM/ORION/issues) and attach the project's change
history (the `.orion.json` file) and the solver log.
