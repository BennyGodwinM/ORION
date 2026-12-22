#!/usr/bin/env python3
"""Records orion-quickstart.mp4: the quick start (a box in a wind tunnel) from the downloadable
ZIP, in the real ORION with real OpenFOAM v2406. Run:
    python3 quickstart.py ORION_BIN OUT.mp4 [WORKDIR]
"""
import pathlib, shutil, subprocess, sys, time, zipfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import env
from rec import Recorder

orion_bin = sys.argv[1]
out = pathlib.Path(sys.argv[2]).resolve()
work = pathlib.Path(sys.argv[3] if len(sys.argv) > 3 else "/tmp/rec/quickstart").resolve()
env.cleanup()
shutil.rmtree(work, ignore_errors=True)
work.mkdir(parents=True)
zip_path = HERE.parent.parent / "user-guide/site/static/downloads/orion-example-quickstart.zip"
with zipfile.ZipFile(zip_path) as z:
    z.extractall(work)
stl = work / "orion-example-quickstart" / "wing-box.stl"
assert stl.is_file()

env.start_display()
wid = env.launch_orion(work, orion_bin, cwd=work)
log = work / "orion.log"
r = Recorder(work / "rec")
r.focus(wid)
r.start()

# 1 ---------------------------------------------------------------- project
r.step("ORION opens on the Geometry workspace. The first start shows a short tour: skip it.")
time.sleep(1.5)
r.click(663, 531)
r.step("Create a project: click New Project, type the name Quickstart, keep the units mm, click Create.")
r.click(312, 245)
r.click(172, 158)
r.type_text("Quickstart", 1.0)
r.click(58, 238)
r.step("Import Geometry: choose wing-box.stl from the downloaded example folder, a box 1000 x 100 x 200 mm made of 12 triangles.")
r.click(333, 155, pause=1.5)
time.sleep(1.5)
r.focus_dialog()
r.key("ctrl+l", 0.8)
r.type_text(str(stl), 1.5)
r.key("Return", 2.5)
r.focus(wid)
r.step("ORION checks the surface: 12 triangles, 0 open-edge loops, so no repair is needed.")
time.sleep(2.5)
shutil.copy(r.shot("s-import"), work / "s-import.png")

# 2 ---------------------------------------------------------------- patch
r.step("Name the surface: scroll to the face view and drag a rectangle around the box to select all 12 faces.")
r.scroll(800, 450, 7)
bx0, by0, bx1, by1 = r.outline_rect((256, 300, 1300, 720))
assert (bx1 - bx0) > 300 and (by1 - by0) > 30, (bx0, by0, bx1, by1)
cx, cy = (bx0 + bx1) // 2, (by0 + by1) // 2
r.drag(bx0 - 12, by0 - 12, bx1 + 12, by1 + 12)
r.step("Right-click the selection, choose Name as patch, and call it wing. The patch type is Wall.")
r.click(cx, cy, button=3, pause=1.0)
r.click(cx + 60, cy + 17, pause=1.0)
r.click(172, 180)
r.type_text("wing", 1.0)
r.click(58, 208, pause=1.2)
r.step("Material point: tell the mesher where the air is, X -5000, Y 50, Z 100 mm (outside the box).")
r.scroll(1000, 450, 25)
r.click(326, 584)
for v in ("-5000", "50", "100"):
    r.select_all_and_type(v, 0.6)
    r.key("Tab", 0.4)
time.sleep(1.5)
shutil.copy(r.shot("s-geometry"), work / "s-geometry.png")

# 3 ---------------------------------------------------------------- mesh
r.step("Open the Mesh workspace. Set the wing surface refinement, min and max level, both to 4.")
r.click(228, 13, pause=1.0)
r.click(178, 545)
r.select_all_and_type("4", 0.5)
r.key("Tab", 0.4)
r.select_all_and_type("4", 0.5)
r.key("Tab", 1.0)
r.step("Click Mesh. snappyHexMesh runs on 3 cores; the whole step takes about 25 seconds.")
off = len(log.read_text(errors="replace"))
r.click(34, 119, pause=1.0)
with r.fast(3):
    r.wait_log(log, "meshing: finished", 240, since=off)
    time.sleep(1.5)
r.step("Meshing is done: about 113,700 cells and every mesh quality check passes. Concave cells is an advisory only.")
time.sleep(4.5)
shutil.copy(r.shot("s-mesh"), work / "s-mesh.png")

# 4 ---------------------------------------------------------------- case setup
r.step("Case Setup: choose the solver family, Steady incompressible RANS (simpleFoam).")
r.click(324, 13, pause=1.0)
r.click(88, 339, pause=1.0)
r.click(150, 369, pause=1.5)
r.step("Step 1 of 4, patch roles: inlet, outlet, the freestream sides and the wing wall are already right. Click Next.")
time.sleep(2.0)
r.click(32, 435, pause=1.0)
r.step("Step 2, boundary conditions: inlet velocity 20 m/s and turbulence intensity 1 %.")
r.click(166, 214)
r.type_text("20", 0.6)
r.click(166, 266)
r.type_text("1", 0.8)
r.step("Tick Monitor forces and moments: moment centre 500, 50, 100 mm and freestream density 1.225.")
r.click(29, 607, pause=1.0)
for y, v in ((666, "500"), (716, "50"), (764, "100"), (814, "1.225")):
    r.click(170, y)
    r.type_text(v, 0.4)
r.scroll(900, 500, 5)
r.step("Reference length 1000 mm and reference area 20000 mm2 turn the forces into coefficients.")
r.click(170, 466)
r.type_text("1000", 0.5)
r.click(170, 518)
r.type_text("20000", 1.0)
shutil.copy(r.shot("s-setup"), work / "s-setup.png")
r.scroll(900, 500, 12)
r.step("The turbulence model stays k-epsilon with wall functions. Click Next twice, then Solve to write the OpenFOAM case.")
time.sleep(1.5)
r.click(88, 249, pause=1.2)
r.click(88, 249, pause=1.2)
r.click(33, 207, pause=2.0)
r.step("ORION says Case written: no manual dictionary edit is needed.")
time.sleep(2.5)

# 5 ---------------------------------------------------------------- run
r.step("Run & Monitor: stop automatically when Cd settles, tolerance 1 % over a window of 50 iterations, then click Apply.")
r.click(440, 13, pause=1.0)
r.click(29, 583, pause=1.0)
r.click(290, 643)
r.select_all_and_type("1", 0.4)
r.click(290, 673)
r.select_all_and_type("50", 0.4)
r.click(49, 703, pause=1.2)
r.step("Click Run. Residuals and force coefficients plot live while the solver writes; it takes about 15 seconds on 3 cores.")
off = len(log.read_text(errors="replace"))
r.click(29, 119, pause=0.5)
r.wait_log(log, "run converged", 120, since=off)
time.sleep(1.0)

# 6 ---------------------------------------------------------------- post
r.step("The stop rule was met and ORION opened Post-Processing: Run 1, converged at about iteration 89.")
time.sleep(4.0)
r.step("Add Cut Plane shows the field on a slice; the table lists the minimum, maximum and mean of every field.")
r.click(60, 127, pause=2.0)
r.scroll(900, 500, 10)
time.sleep(3.0)
r.step("Open Force Breakdown: pressure, viscous and total force on the wing. Drag is about 5.2 N, lift is about zero.")
r.click(74, 725, pause=1.0)
r.scroll(900, 500, 6)
time.sleep(4.0)
shutil.copy(r.shot("s-forces"), work / "s-forces.png")

# 7 ---------------------------------------------------------------- history, save
r.step("History & Trust lists every change you made, with the old value, the new value and the time.")
r.click(723, 13, pause=2.0)
time.sleep(3.0)
r.step("Press Ctrl+S to save the project. The case is a normal OpenFOAM case in Quickstart.case.")
r.focus(wid)
r.key("ctrl+s", 2.0)
time.sleep(2.0)
shutil.copy(r.shot("s-end"), work / "s-end.png")
r.stop()

title = r.card(
    "title", "ORION quick start: from an STL file to a converged result",
    "A real screen recording of ORION v0.1.0 driving OpenFOAM v2406, made on the Linux development "
    "build in a virtual display with software rendering.\n"
    "The ORION screens, clicks and results are the same as on Windows. The window frame and the file "
    "dialog use the Linux look, and waiting periods are sped up and marked on screen.\n"
    "Follow along with the downloadable example and chapter 3 of the user guide.")
end = r.card(
    "end", "That is the whole workflow",
    "Geometry, patch, mesh, case setup, solve, results and a saved project, in one pass.\n"
    "Next: the finite-wing example and the airfoil polar example, each with its own video.\n"
    "Example files and the user guide: https://bennygodwinm.github.io/ORION/")
r.build(out, title, end)
print("wrote", out)
