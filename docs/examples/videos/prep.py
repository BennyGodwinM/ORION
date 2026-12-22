import pathlib, shutil, sys, time, zipfile
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import env
from rec import Recorder
work = pathlib.Path("/tmp/rec/prep"); env.cleanup()
shutil.rmtree(work, ignore_errors=True); work.mkdir(parents=True)
stl = "/home/user/orion/docs/examples/quickstart-wing-box/wing-box.stl"
env.start_display(); wid = env.launch_orion(work, "/home/user/orion/target/release/orion", cwd=work)
r = Recorder("/tmp/rec/dev"); r.focus(wid)
r.click(663, 531); r.click(312, 245); r.click(172, 158); r.type_text("Quickstart"); r.click(58, 238)
r.click(333, 155, pause=1.5); time.sleep(1.5); r.focus_dialog(); r.key("ctrl+l"); r.type_text(stl, 1.5); r.key("Return", 2.5); r.focus(wid)
print("ready")
