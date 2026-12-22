"""Super+F: fullscreen on and off. Usage: python3 tests/fullscreen_key.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = bad = 0
w = WM(profile="release", sizes=("1920x1080",), size="2560x1440")
def ok(c, what):
    global n, bad
    n += 1; bad += not c; print("ok" if c else "FEHLER", what, flush=True)
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def geo(a): g = win(a); return g["x"], g["y"], g["w"], g["h"]
def key(k="Mod4+f"): w(f"key {k}"); time.sleep(.6)
scr = [tuple(map(int, re.search(r" (-?\d+),(-?\d+) (\d+)x(\d+)", l).groups())) for l in w("dump") if l.startswith("screen ")]; print(scr)
key(); ok(True, "no window: nothing happens")
w("exec alacritty --class probe -e sh -c 'cat > getippt'"); w.wait(lambda: win("probe") and win("probe")["w"] > 100, 15, "alacritty"); time.sleep(.8)
i = win("probe")["id"]; old = geo("probe"); print(old)
key(); ok(win("probe")["full"] == "true" and geo("probe") in scr, f"fullscreen {geo('probe')}"); w(f"shot {OUT}/voll.png")
key(); ok(win("probe")["full"] == "false" and geo("probe") == old, f"and back to the old place {geo('probe')}")
w(f"toscreen {i} 1"); time.sleep(.5); b = geo("probe"); key(); ok(geo("probe") == scr[1], f"on the other monitor it fills that one {geo('probe')}"); key(); ok(geo("probe") == b, "and back there")
w(f"toscreen {i} 0"); time.sleep(.5); b = geo("probe")
w(f"click {b[0] + 100} {b[1] - 10} 3"); w("key Down"); w("key Return"); time.sleep(.6); m = geo("probe"); ok(m[2] > b[2], "maximized")
key(); ok(geo("probe") in scr, "maximized -> fullscreen"); key(); ok(geo("probe") == m and win("probe")["full"] == "false", "back to maximized")
w(f"click {m[0] + 100} {m[1] - 10} 3"); w("key Down"); w("key Return"); time.sleep(.6); ok(geo("probe") == b, "and to the first size")
time.sleep(.4); w(f"dbl {b[0] + 150} {b[1] - 10}"); ok(win("probe")["shaded"] == "true", "shaded"); key(); ok(win("probe")["full"] == "true" and win("probe")["shaded"] == "false", "a shaded window unrolls"); key(); ok(geo("probe") == b, "and is a normal window after that")
w(f"click {b[0] + 100} {b[1] - 10} 3"); ok(True, "menu"); w(f"shot {OUT}/menu.png"); w("key Escape")
w("key o"); w("key f"); w("key Return"); f = w.tmp / "getippt"; w.wait(lambda: f.exists() and f.read_text(), what="typed"); ok(f.read_text() == "of\n", f"F alone reaches the program, Super+F does not {f.read_text()!r}")
cmd = w.tmp / "cmds"; cmd.write_text('make("xprobe", 800, 600); w.map()\n'); w(f"exec python3 {ROOT}/tests/xgame.py {cmd}"); w.wait(lambda: win("xprobe"), 15, "X11"); time.sleep(.8)
b = geo("xprobe"); key(); ok(geo("xprobe") in scr and win("xprobe")["full"] == "true", "an X11 program too"); key(); ok(geo("xprobe") == b, "and back")
conf = w.tmp / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True, exist_ok=True)
conf.write_text('{ FullscreenKey = None; }'); time.sleep(1.5); key(); ok(win("xprobe")["full"] == "false", "switched off")
conf.write_text('{ FullscreenKey = "Mod4+F11"; }'); time.sleep(1.5); key("Mod4+F11"); ok(win("xprobe")["full"] == "true", "another key")
w.quit(); print(n - bad, "von", n); sys.exit(bool(bad))
