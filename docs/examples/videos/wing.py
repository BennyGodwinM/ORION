#!/usr/bin/env python3
"""Records orion-finite-wing.mp4: the finite-wing example from the downloadable ZIP, in the real
ORION with real OpenFOAM v2406: Import mesh, import the setup, an alpha study of 0, 4 and 8 degrees
run three cases at once, the study results, then the sectional loads with `orion export-loads` in
a terminal (the GUI has no export-loads button). Run:
    python3 wing.py ORION_BIN OUT.mp4 [WORKDIR]
"""
import pathlib, shutil, subprocess, sys, time, zipfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import env
from rec import Recorder

orion_bin = pathlib.Path(sys.argv[1]).resolve()
out = pathlib.Path(sys.argv[2]).resolve()
work = pathlib.Path(sys.argv[3] if len(sys.argv) > 3 else "/tmp/rec/wing").resolve()
env.cleanup()
shutil.rmtree(work, ignore_errors=True)
work.mkdir(parents=True)
zip_path = HERE.parent.parent / "user-guide/site/static/downloads/orion-example-finite-wing.zip"
with zipfile.ZipFile(zip_path) as z:
    z.extractall(work)
ex = work / "orion-example-finite-wing"
msh, setup = ex / "wing.msh", ex / "wing-setup.toml"
assert msh.is_file() and setup.is_file()

env.start_display()
wid = env.launch_orion(work, orion_bin, cwd=work)
log = work / "orion.log"
r = Recorder(work / "rec")
r.focus(wid)
r.start()


def pick_file(path, pause_after=3.0):
    time.sleep(1.5)
    r.focus_dialog()
    r.key("ctrl+l", 0.8)
    r.type_text(str(path), 1.5)
    r.key("Return", pause_after)
    r.focus(wid)


def shot(name):
    shutil.copy(r.shot(name), work / f"{name}.png")


# 1 ---------------------------------------------------------------- project
r.step("ORION opens on the Geometry workspace. The first start shows a short tour: skip it.")
time.sleep(1.5)
r.click(663, 531)
r.step("Create a project called Finite wing. This mesh is in metres, so set the units to m, then click Create.")
r.click(312, 245)
r.click(172, 158)
r.type_text("Finite wing", 1.0)
r.click(78, 208, pause=1.0)
r.click(50, 298, pause=1.0)
r.click(58, 238)

# 2 ---------------------------------------------------------------- mesh
r.step("Mesh workspace: click Import mesh and choose wing.msh, a Gmsh mesh of 110,865 tetrahedra made for this example.")
r.click(228, 13, pause=1.5)
r.click(62, 149, pause=1.5)
pick_file(msh, 2.0)
r.step("ORION converts it with gmshToFoam, then runs checkMesh -allGeometry. The converter reads the names as patch types.")
with r.fast(4):
    r.wait_log(log, "finished; 10 of 10 quality checks passed", 240)
time.sleep(1.0)
r.step("All 10 quality checks pass. The worst non-orthogonality is 68.9 degrees against ORION's limit of 70.")
time.sleep(3.0)
shot("s-mesh")

# 3 ---------------------------------------------------------------- case setup
r.step("Case Setup: choose the solver family, Steady incompressible RANS (simpleFoam).")
r.click(324, 13, pause=1.5)
r.click(88, 339)
r.click(150, 369, pause=1.5)
r.step("Import setup reads wing-setup.toml: the patch roles, inflow, k-epsilon, forces and the reference area. Nothing is typed by hand.")
r.click(232, 409, pause=1.5)
pick_file(setup, 3.0)
time.sleep(2.0)
shot("s-roles")

r.step("The wing patch is a Wall; inlet, outlet and farfield are Freestream; the symmetry plane was set by its name.")
time.sleep(3.0)
r.step("Add a parameter called alpha, the angle of attack. Then add a factor with the values 0, 4, 8.")
r.click(188, 621)
r.type_text("alpha", 0.8)
r.click(847, 621, pause=1.0)
r.click(64, 815, pause=1.0)
r.click(453, 793)
r.type_text("0, 4, 8", 1.0)
time.sleep(1.0)

# step through the wizard pages and write the case
r.step("Step through the four pages with Next. The inflow, reference length 1 m, reference area 2 m2 and moment centre are already filled in.")
TPL = HERE / "tpl"
r.scroll_up(1000, 500, 30)
r.click(32, 375, pause=1.5)
time.sleep(2.0)
shot("s-page2")
r.click_template(TPL / "next_b.png")
time.sleep(1.5)
r.click_template(TPL / "next_b.png")
time.sleep(1.5)
shot("s-page4")
r.step("Click Solve. ORION writes the OpenFOAM case: no manual dictionary edit is needed.")
r.click_template(TPL / "solve.png")
time.sleep(2.0)
shot("s-solved")
r.step("Run study queues three cases, alpha 0, 4 and 8, each with its own copy of the case.")
time.sleep(1.0)
r.click_template(TPL / "run_study.png")
shot("s-queued")

# 4 ---------------------------------------------------------------- run
r.step("Run & Monitor lists the three queued cases. Run three at once, then click Run queue.")
r.click(446, 13, pause=1.5)
r.click(120, 823)
r.select_all_and_type("3", 0.6)
r.key("Tab", 0.5)
r.click(184, 793, pause=2.0)
shot("s-running")


def solver_running():
    return subprocess.run(["pgrep", "-x", "simpleFoam"], capture_output=True).returncode == 0


r.step("The three solvers run at once, one core each. The wait is shown sped up; in real time it takes about a minute and a half.")
with r.fast(8):
    t0 = time.time()
    while not solver_running() and time.time() - t0 < 60:
        time.sleep(0.5)
    while solver_running() and time.time() - t0 < 900:
        time.sleep(1.0)
    time.sleep(3.0)
r.step("Done: alpha 0 and 8 converged. Alpha 4 used all 400 iterations and is flagged Finished (not converged).")
time.sleep(4.0)
shot("s-done")

# 5 ---------------------------------------------------------------- results
r.step("Back on Case Setup, press Refresh in Study results: all 3 cases have results.")
r.click(324, 13, pause=1.5)
r.click_template(TPL / "refresh.png")
time.sleep(2.0)
r.scroll(20, 500, 8, pause=2.5)
shot("s-results")
r.step("The plot shows Cl against alpha and the table lists every coefficient. Cl rises from 0 at 0 degrees to 0.50 at 8 degrees.")
time.sleep(5.0)

# 6 ---------------------------------------------------------------- terminal
r.step("The sectional loads are a command-line step: a terminal on the project folder, then orion export-loads.")
term = subprocess.Popen(
    ["xterm", "-geometry", "150x41+0+0", "-bg", "#0e1118", "-fg", "#dde3ee", "-fa", "DejaVu Sans Mono", "-fs", "13",
     "-e", "env", "PS1=$ ", f"PATH={orion_bin.parent}:/usr/bin:/bin", "bash", "--norc", "--noprofile"],
    cwd=work / "Documents", env=env.env_vars(work))
time.sleep(2.0)
tw = r.xdo("search", "--class", "xterm").split()[0]
r.focus(tw)
r.type_text("orion --version", 0.6)
r.key("Return", 1.0)
r.step("Export the loads of the alpha 8 case: 20 strips along the span, wing patch only.")
r.type_text('orion export-loads "Finite wing.study/case-003" --out wing-alpha8-loads.csv --patches wing_wall --axis y --sections 20 --label "alpha 8 deg"', 1.0)
r.key("Return", 4.0)
r.step("List the strips: span position and lift per metre. It falls from 38 N/m at the root to about 20 N/m at the tip.")
r.type_text("grep -v '^#' wing-alpha8-loads-sections.csv | awk -F, 'NR==1{print \"strip  y_m   lift_N_per_m\";next}{printf \"%5d %6.3f %9.2f\\n\",$1,$4,$13}'", 1.0)
r.key("Return", 5.0)
r.step("Pressure only: the file header says so, because the case has no wallShearStress field. The strips add up to the total force.")
r.type_text("grep -E 'PRESSURE ONLY|total force' wing-alpha8-loads-sections.csv | tr ';' '\\n'", 1.0)
r.key("Return", 6.0)
shot("s-terminal")
r.stop()
term.terminate()

title = r.card(
    "title", "ORION finite wing: an alpha sweep and sectional loads",
    "A real screen recording of ORION v0.1.0 driving OpenFOAM v2406, made on the Linux development "
    "build in a virtual display with software rendering.\n"
    "The ORION screens, clicks and results are the same as on Windows. The window frame and the file "
    "dialog use the Linux look, and waiting periods are sped up and marked on screen.\n"
    "The last part is a terminal, because exporting sectional loads is a command-line step.")
end = r.card(
    "end", "Where to go next",
    "Half wing, NACA 0012, aspect ratio 4, 110,865 tetrahedra, k-epsilon, speed 10 m/s. "
    "CL 0.00, 0.26, 0.50 at 0, 4, 8 degrees; the drag is not a design number on this mesh.\n"
    "Download the example, with the expected results, from the user guide: https://bennygodwinm.github.io/ORION/")
r.build(out, title, end)
print("wrote", out)
