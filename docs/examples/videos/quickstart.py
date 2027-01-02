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
r.click(935, 566)
r.step("Create a project: click New Project, type the name Quickstart, keep the units mm, click Create.")
r.click(301, 313, pause=1.5)
r.click(182, 194)
r.type_text("Quickstart", 1.0)
r.click(59, 365, pause=1.5)
r.step("Import Geometry: choose wing-box.stl from the downloaded example folder, a box 1000 x 100 x 200 mm made of 12 triangles.")
r.click(311, 193, pause=1.5)
time.sleep(1.0)
r.focus_dialog()
r.key("ctrl+l", 0.8)
r.type_text(str(stl), 1.5)
r.key("Return", 3.0)
r.focus(wid)
r.step("ORION checks the surface: 12 triangles, 0 open-edge loops, so no repair is needed.")
time.sleep(3.0)
shutil.copy(r.shot("s-import"), work / "s-import.png")

# 2 ---------------------------------------------------------------- patch
r.step("Name the surface: drag a rectangle around the box in the top view under the 3D view. All 12 faces are selected.")
r.drag(246, 606, 724, 682)
time.sleep(1.5)
r.step("Right-click the selection, choose Name as patch, type wing and click Create.")
r.click(480, 650, button=3, pause=1.0)
r.click(540, 668, pause=1.2)
r.type_text("wing", 1.0)
r.click(59, 245, pause=1.5)
r.step("In the panel on the right, the patch wing (12 faces) has the type Wall.")
r.scroll(1170, 450, 14, pause=2.5)
shutil.copy(r.shot("s-patch"), work / "s-patch.png")
r.step("ORION has already placed the material point in the air, outside the box: X -5000, Y 50, Z 100 mm.")
r.scroll(1170, 450, 25, pause=3.0)
shutil.copy(r.shot("s-geometry"), work / "s-geometry.png")

# 3 ---------------------------------------------------------------- mesh
r.step("Open the Mesh workspace. Set the wing surface refinement, min and max level, both to 4.")
r.click(175, 64, pause=1.5)
r.click(199, 621)
r.select_all_and_type("4", 0.5)
r.key("Tab", 0.4)
r.select_all_and_type("4", 0.5)
r.key("Tab", 1.5)
r.step("Click Mesh. snappyHexMesh runs on 3 cores; the wait is shown sped up.")
off = len(log.read_text(errors="replace"))
r.click(35, 157, pause=1.0)
with r.fast(3):
    r.wait_log(log, "meshing: finished", 300, since=off)
    time.sleep(1.5)
r.step("Meshing is done: about 113,700 cells (bottom bar) and every mesh quality check passes.")
time.sleep(3.0)
r.scroll(1350, 500, 5)
r.step("All 11 checks pass. Concave cells is an advisory only, which is normal for snappyHexMesh.")
time.sleep(3.5)
shutil.copy(r.shot("s-mesh"), work / "s-mesh.png")

# 4 ---------------------------------------------------------------- case setup
r.step("Case Setup: choose the solver family, Steady incompressible RANS (simpleFoam).")
r.click(1522, 862, pause=1.5)
r.click(104, 409, pause=1.0)
r.click(171, 439, pause=1.5)
r.step("Step 1 of 4, patch roles: inlet, outlet, the freestream sides and the wing wall are already right. Click Next.")
time.sleep(2.5)
r.click(32, 523, pause=1.5)
r.step("Step 2, boundary conditions: inlet velocity 20 m/s and turbulence intensity 1 %.")
r.click(188, 295)
r.type_text("20", 0.6)
r.click(188, 347)
r.type_text("1", 0.8)
r.step("Tick Monitor forces and moments: moment centre 500, 50, 100 mm and freestream density 1.225.")
r.click(40, 689, pause=1.0)
r.scroll(900, 500, 6, pause=1.5)
for y, v in ((267, "500"), (317, "50"), (366, "100"), (415, "1.225")):
    r.click(193, y)
    r.type_text(v, 0.4)
r.step("Reference length 1000 mm and reference area 20000 mm2 turn the forces into coefficients.")
r.click(193, 468)
r.type_text("1000", 0.5)
r.click(193, 520)
r.type_text("20000", 1.5)
shutil.copy(r.shot("s-setup"), work / "s-setup.png")
r.step("The turbulence model stays k-epsilon with wall functions. Click Next.")
r.scroll(900, 500, 30, pause=2.5)
r.click(91, 754, pause=2.0)
r.step("Step 3, numerics: the defaults are right for this case. Scroll down and click Next.")
time.sleep(2.0)
r.scroll(900, 500, 30, pause=1.5)
r.click(91, 754, pause=2.0)
r.step("Step 4, review: check the values, scroll to the end and click Write case.")
time.sleep(3.0)
r.scroll(900, 500, 30, pause=2.0)
r.click_template(HERE / "tpl" / "write_case.png", region=(0, 120, 200, 840), scroll_at=(900, 500), tries=20)
r.step("ORION says Case written: no manual dictionary edit is needed.")
time.sleep(3.0)
shutil.copy(r.shot("s-written"), work / "s-written.png")

# 5 ---------------------------------------------------------------- run
r.step("Run & Monitor: stop automatically when Cd settles, tolerance 1 % over a window of 50 iterations, then click Apply.")
r.click(1514, 862, pause=1.5)
r.click(40, 739, pause=1.0)
r.click(228, 799)
r.select_all_and_type("1", 0.4)
r.click(228, 829)
r.select_all_and_type("50", 0.4)
r.scroll(900, 500, 4, pause=1.5)
r.click(61, 539, pause=1.5)
r.scroll_up(900, 500, 30, pause=1.5)
r.step("Click Run. The solver runs on 3 cores while ORION reads its output.")
off = len(log.read_text(errors="replace"))
r.click(40, 157, pause=0.5)
for i in range(4):
    time.sleep(3.0)
    shutil.copy(r.shot("s-running"), work / f"s-running{i}.png")
r.wait_log(log, "run converged", 200, since=off)
time.sleep(1.0)

# 6 ---------------------------------------------------------------- post
r.step("The stop rule was met and ORION opened Post-Processing: Run 1 converged after about 90 iterations.")
time.sleep(5.0)
shutil.copy(r.shot("s-post"), work / "s-post.png")
r.step("Further down, a table lists the minimum, maximum and mean of every field.")
r.scroll(968, 700, 10, pause=2.0)
time.sleep(3.0)
shutil.copy(r.shot("s-fields"), work / "s-fields.png")
r.step("Open Force Breakdown: pressure, viscous and total force on the wing. Drag is about 5.2 N, lift is about zero.")
p = r.find(HERE / "tpl" / "force.png", region=(0, 120, 300, 840))
assert p, "Force Breakdown header not found"
r.click(*p, pause=1.5)
r.scroll(968, 700, 4, pause=2.0)
time.sleep(4.0)
shutil.copy(r.shot("s-forces"), work / "s-forces.png")

# 7 ---------------------------------------------------------------- history, save
r.step("History & Trust lists every change you made, with the old value, the new value and the time.")
r.click(705, 64, pause=2.0)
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
    "Geometry, patch, mesh, case setup, run, results and a saved project, in one pass.\n"
    "Next: the finite-wing example and the airfoil polar example, each with its own video.\n"
    "Example files and the user guide: https://bennygodwinm.github.io/ORION/")
r.build(out, title, end)
print("wrote", out)
