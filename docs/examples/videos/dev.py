#!/usr/bin/env python3
"""Development helper: drive a running ORION by hand. `dev.py shot NAME`, `click X Y`, `type TEXT`, `key K`."""
import sys, pathlib
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from rec import Recorder
r = Recorder("/tmp/rec/dev")
wid = r.xdo("search", "--name", "ORION").split()[0]
cmd, args = sys.argv[1], sys.argv[2:]
if cmd == "fd":
    print(r.focus_dialog())
elif cmd == "fw":
    r.focus(wid)
if cmd == "shot":
    print(r.shot(args[0]))
elif cmd == "click":
    r.click(int(args[0]), int(args[1]))
elif cmd == "type":
    r.type_text(args[0])
elif cmd == "key":
    r.key(args[0])
elif cmd == "drag":
    r.drag(*map(int, args))
