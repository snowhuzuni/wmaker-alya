"""A game holds the pointer only while it has the focus. Usage: python3 tests/pointer_hold.py [BINARY_DIR_PROFILE]"""
import sys
from wmtest import *
w = WM(profile=sys.argv[1] if len(sys.argv) > 1 else "release", sizes=("1920x1080",), size="2560x1440"); n = 0; bad = 0
def ok(c, what):
    global n, bad
    n += 1; bad += not c; print("ok" if c else "FEHLER", what, flush=True)
cmd = w.tmp / "cmds"; cmd.touch()
def log(): p = pathlib.Path(str(cmd) + ".out"); return p.read_text() if p.exists() else ""
def do(l):
    with cmd.open("a") as f: f.write(l + "\n")
    w.wait(lambda: f"did {l}\n" in log() or "error" in log(), what=l); assert "error" not in log(), log(); time.sleep(.8)
def ptr(): return tuple(float(x) for x in next(l for l in w("dump") if l.startswith("ptr")).split()[1:3])
def focus(): return next(l for l in w("dump") if l.startswith("ws")).split("focus ")[1].split(" panel")[0]
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def inside(p, g): return g["x"] <= p[0] < g["x"] + g["w"] and g["y"] <= p[1] < g["y"] + g["h"]
scr = [tuple(map(int, re.search(r" (-?\d+),(-?\d+) (\d+)x(\d+)", l).groups())) for l in w("dump") if l.startswith("screen ")]
print("screens", scr)
w(f"exec python3 {ROOT}/tests/clip_client.py brave {w.tmp}/o"); w.wait(lambda: win("brave"), 15, "brave")
b = win("brave"); w(f"toscreen {b['id']} 1")
time.sleep(.4); b = win("brave"); print("brave", b)
w(f"exec python3 {ROOT}/tests/xgame.py {cmd}"); w.wait(lambda: "ready" in log(), 15, "X11")
do(f'make("spiel", 800, 600); bare(); w.map()'); g = win("spiel"); print("spiel", g)
mx, my = g["x"] + 400, g["y"] + 300
w(f"click {mx} {my}"); time.sleep(.3)
do('w.grab_pointer(True, X.ButtonPressMask | X.PointerMotionMask, X.GrabModeAsync, X.GrabModeAsync, w, X.NONE, X.CurrentTime)')
w("rel 3000 0"); time.sleep(.3); ok(inside(ptr(), g), f"the game holds the pointer {ptr()}")
w("rel -100 0"); time.sleep(.2); old = ptr()
w("key Mod1+Tab"); time.sleep(.6)
ok(str(b["id"]) in focus(), "Alt+Tab focuses the other window " + focus()); ok(inside(ptr(), win("brave")), f"the pointer comes along {ptr()}")
p = ptr(); w("rel 25 10"); time.sleep(.2); ok(ptr() == (p[0] + 25, p[1] + 10), "and moves freely there")
w("rel -5000 0"); w("rel 0 -5000"); time.sleep(.2); ok(not inside(ptr(), g) , f"to the edge of the desktop as well {ptr()}")
w("key Mod1+Tab"); time.sleep(.6)
ok(str(g["id"]) in focus(), "Alt+Tab back to the game"); ok(ptr() == old, f"pointer back where it was {ptr()} {old}")
do('w.grab_pointer(True, X.ButtonPressMask | X.PointerMotionMask, X.GrabModeAsync, X.GrabModeAsync, w, X.NONE, X.CurrentTime)')  # Xwayland forgot it, games ask again
w("rel 1 0"); w("rel 3000 0"); time.sleep(.3); ok(inside(ptr(), g), f"and held again {ptr()}")
do("d.ungrab_pointer(X.CurrentTime)"); w("rel -3000 0"); time.sleep(.2); ok(not inside(ptr(), g), "free after the game lets go itself")
# the same with a hidden pointer, as in a game with mouse look: it does not move at all
c = win("spiel"); w(f"click {c['x'] + 400} {c['y'] + 300}"); time.sleep(.3)
do("b = w.create_pixmap(1, 1, 1); b.fill_rectangle(b.create_gc(foreground=0), 0, 0, 1, 1); w.change_attributes(cursor=b.create_cursor(b, (0, 0, 0), (0, 0, 0), 0, 0))")
do('w.grab_pointer(True, X.ButtonPressMask | X.PointerMotionMask, X.GrabModeAsync, X.GrabModeAsync, w, X.NONE, X.CurrentTime)'); do("w.warp_pointer(400, 300)")
old = ptr(); w("rel 40 0"); w("rel 40 0"); time.sleep(.2); ok(ptr() == old, f"mouse look: the pointer is locked {ptr()}")
w("key Mod1+Tab"); time.sleep(.6); ok(str(b["id"]) in focus() and inside(ptr(), win("brave")), f"Alt+Tab: the pointer comes along {ptr()}")
p = ptr(); w("rel 25 10"); w("rel 25 10"); time.sleep(.2); ok(ptr() == (p[0] + 50, p[1] + 20), f"and moves {ptr()}")
w("rel -3000 100"); time.sleep(.2); ok(ptr()[0] < 2560, f"also over the game, without getting caught {ptr()}"); w("rel 10 0"); w("rel 10 0"); time.sleep(.3); z = ptr(); w("rel 10 0"); ok(ptr()[0] == z[0] + 10, "and on")
w("key Mod1+Tab"); time.sleep(.6); ok(str(g["id"]) in focus() and inside(ptr(), g), f"back in the game {ptr()}")
w("rel 1 0"); time.sleep(.3); z = ptr(); w("rel 40 0"); ok(ptr() == z, f"which holds it again {ptr()}")
do("d.ungrab_pointer(X.CurrentTime); w.destroy()"); w("rel 900 0"); time.sleep(.2); ok(ptr() != z, "free once the game is gone")
do('make("zwei", 300, 200); w.map()')
q = ptr(); w("key Mod1+Tab"); time.sleep(.5); ok(ptr() == q, "without a game Alt+Tab leaves the pointer alone")
w.quit(); print(n - bad, "von", n); sys.exit(bool(bad))
