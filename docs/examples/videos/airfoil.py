#!/usr/bin/env python3
"""Records orion-airfoil-polar.mp4: the airfoil polar example from the downloadable ZIP, run for
real (ORION headless sweep, OpenFOAM v2406) in a terminal. This is a terminal video on purpose:
the GUI cannot import this example's pre-built 2D mesh (see the end card). Run:
    python3 airfoil.py ORION_BIN OUT.mp4 [WORKDIR]
"""
import pathlib, shutil, subprocess, sys, time, zipfile

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import env
from rec import Recorder

orion_bin = pathlib.Path(sys.argv[1]).resolve()
out = pathlib.Path(sys.argv[2]).resolve()
work = pathlib.Path(sys.argv[3] if len(sys.argv) > 3 else "/tmp/rec/airfoil").resolve()
env.cleanup()
shutil.rmtree(work, ignore_errors=True)
work.mkdir(parents=True)
zip_path = HERE.parent.parent / "user-guide/site/static/downloads/orion-example-airfoil-polar.zip"
with zipfile.ZipFile(zip_path) as z:
    z.extractall(work)
ex = work / "orion-example-airfoil-polar"
assert (ex / "sweep.toml").is_file()

env.start_display()
r = Recorder(work / "rec")
r.start()
term = subprocess.Popen(
    ["xterm", "-geometry", "150x41+0+0", "-bg", "#0e1118", "-fg", "#dde3ee", "-fa", "DejaVu Sans Mono", "-fs", "13",
     "-e", "env", "PS1=$ ", f"PATH={orion_bin.parent}:/usr/local/bin:/usr/bin:/bin", "bash", "--norc", "--noprofile"],
    cwd=ex, env=env.env_vars(work))
time.sleep(2.0)
tw = r.xdo("search", "--class", "xterm").split()[0]
r.focus(tw)


def run(cmd, wait=1.0):
    r.type_text(cmd, 0.8)
    r.key("Return", wait)


r.step("Unzip the example. The folder holds the project, the base case with its mesh, the setup as text and a sweep file.")
run("ls", 3.0)
r.step("sweep.toml names the project, the base case and five angles of attack, two cases at a time.")
run("cat sweep.toml | tr '\\n' ' ' | fold -w 140", 5.0)
r.key("ctrl+l", 0.5)
r.step("Run the sweep with orion --headless. It copies the base case five times, sets the angle in each and runs OpenFOAM.")
run("orion --headless sweep.toml --openfoam Ubuntu:v2406", 2.0)


def solver_running():
    return subprocess.run(["pgrep", "-x", "simpleFoam"], capture_output=True).returncode == 0


r.step("Five simpleFoam runs, two at a time. The wait is shown sped up; in real time it takes about a minute.")
with r.fast(8):
    t0 = time.time()
    while not solver_running() and time.time() - t0 < 120:
        time.sleep(0.5)
    while solver_running() and time.time() - t0 < 1500:
        time.sleep(1.0)
    time.sleep(4.0)
r.step("One line per case: all five completed.")
time.sleep(4.0)
r.key("ctrl+l", 0.5)
r.step("Export the polar: lift, drag and moment per case, with the identity of the build and the inputs.")
run("orion export-polar --out polar sweep-variants", 3.0)
r.step("Alpha, CL and CD from your run. The iteration count is the last one written.")
run("grep -v '^#' polar/polar.csv | awk -F, 'NR==1{print \"case       alpha      CL        CD     iters\";next}{printf \"%s %5.1f %9.4f %9.5f %6d\\n\",$1,$2,$5,$6,$8}'", 4.0)
r.step("The same columns from the verified run shipped in expected/. They match to the digits shown.")
run("grep -v '^#' expected/polar.csv | awk -F, 'NR>1{printf \"%s %5.1f %9.4f %9.5f %6d\\n\",$1,$2,$5,$6,$8}'", 5.0)
r.key("ctrl+l", 0.5)
r.step("The fitted polar for AVIDES: zero-lift drag, induced-drag factor and lift slope per degree (0.096; thin-airfoil theory gives 0.110).")
run("grep -v '^#' polar/aero_cfd.toml | cut -c1-140", 6.0)
shot = r.shot("s-terminal")
shutil.copy(shot, work / "s-terminal.png")
r.stop()
term.terminate()

title = r.card(
    "title", "ORION airfoil polar: a NACA 0012 sweep from 0 to 8 degrees",
    "A real screen recording of ORION v0.1.0 driving OpenFOAM v2406, made on the Linux development "
    "build. It is a terminal video: the sweep runs with orion --headless, the same engine the app uses.\n"
    "Waiting periods are sped up and marked on screen.\n"
    "Why not the app window? The GUI cannot load this example's 2D mesh yet; the last card says what is missing.")
end = r.card(
    "end", "What the app cannot do for this example yet",
    "1. There is no 2D airfoil mesh tool in the app: the O-grid comes from orion airfoil-grid, a command.\n"
    "2. Import mesh reads Gmsh and Fluent files only, and refuses a mesh whose non-orthogonality is above 70. "
    "This O-grid reaches 81 near the trailing edge, so it ships ready-made.\n"
    "The angle-of-attack study itself works in the app: see the finite-wing video. "
    "Files and guide: https://bennygodwinm.github.io/ORION/")
r.build(out, title, end)
print("wrote", out)
