"""Ghostty asks for a frame before its window exists: it has to get one and be movable. Usage: python3 tests/ghostty.py PICTURE_DIR"""
import os, subprocess, sys, pathlib, tempfile, time, re
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True)
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); w = WM(profile="release", size="1280x800", home=home)
w("exec env WAYLAND_DEBUG=1 GDK_BACKEND=wayland ghostty --gtk-single-instance=false > %s/g.log 2>&1" % OUT); time.sleep(6)
def win(): return next(re.search(r"at (-?\d+),(-?\d+) (\d+)x(\d+) .*framed=(\w+)", l).groups() for l in w("dump") if l.startswith("win ") and "ghostty" in l)
a = win(); w(f"shot {OUT}/ghostty.png"); assert a[4] == "true", "no frame"
x, y, cw, ch = map(int, a[:4]); tx, ty = x + cw // 2, y - 10
w(f"move {tx} {ty}"); w("down"); w(f"move {tx + 60} {ty + 50}"); w(f"move {tx + 120} {ty + 90}"); w("up"); time.sleep(.5)
b = win(); assert (b[0], b[1]) != (a[0], a[1]), "cannot be moved"; w(f"shot {OUT}/verschoben.png"); 
rx, ry = int(b[0]) + cw - 2, int(b[1]) + ch + 4
w(f"move {rx} {ry}"); w("down"); w(f"move {rx - 60} {ry - 40}"); w(f"move {rx - 120} {ry - 90}"); w("up"); time.sleep(1)
c = win(); assert (c[2], c[3]) != (b[2], b[3]), "cannot be resized"; print("ok", a, b, c)
