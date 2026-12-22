"""Monitors, scaling, X11 programs and drawers. Usage: python3 tests/screens.py [picture directory]"""
import sys
from wmtest import *

OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(tempfile.mkdtemp())
done = []
def ok(c, what):
    assert c, what + "\n" + "\n".join(w("dump"))
    done.append(what); print("ok ", what, flush=True)
def screens():
    r = {}
    for l in w("dump"):
        m = re.match(r"screen (\S+) (-?\d+),(-?\d+) (\d+)x(\d+) @(\S+) main=(\w+)", l)
        if m: r[m[1]] = (*map(int, m.group(2, 3, 4, 5)), float(m[6]), m[7] == "true")
    return r
def conf(text):
    c = home / "GNUstep/Defaults/WindowMaker"; c.parent.mkdir(parents=True, exist_ok=True)
    c.write_text(text); time.sleep(1.2)
new = lambda known=(): next((x for x in w.wins().values() if x["dockapp"] == "false" and x["id"] not in known), None)
def drag(x, y, x2, y2, b=1):
    w(f"move {x} {y}"); w(f"down {b}"); w(f"move {(x + x2) // 2} {(y + y2) // 2}"); w(f"move {x2} {y2}"); w(f"up {b}")

w = WM(size="1280x800", profile="release", sizes=["1920x1200@1.5"]); home = w.tmp; (home / ".zshrc").touch()
s = screens(); ok(s["WMAKER-1"][:4] == (0, 0, 1280, 800) and s["WMAKER-2"][:5] == (1280, 0, 1280, 800, 1.5), "two monitors side by side, the second one scaled")
w("exec alacritty"); a = w.wait(new, what="alacritty"); time.sleep(.7); a = new(); i = a["id"]; W = lambda: w.wins()[i]
drag(a["x"] + 100, a["y"] - 10, 1700, 200); b = W(); ok(b["x"] > 1280, "window dragged to the other monitor")
time.sleep(.6); w(f"shot {OUT}/two.png")
w("click 1700 190 3"); m = next(l for l in w("dump") if l.startswith("menu")); ok("at 1700,190" in m, "menu opens where the pointer is"); w(f"shot {OUT}/menu2.png"); w("key Down"); w("key Return")
w.wait(lambda: W()["w"] > 1200, what="maximize"); time.sleep(.3); b = W(); ok(b["x"] == 1281 and b["x"] + b["w"] == 2559, "maximizes on its own monitor, over the full width"); w(f"shot {OUT}/max2.png")
w("unplug WMAKER-2"); time.sleep(.5); b = W(); ok(len(screens()) == 1 and 0 <= b["x"] and b["x"] + b["w"] <= 1216, "window returns when its monitor is unplugged")
w("plug 1920x1200@1.5"); time.sleep(.6); b = W(); ok(b["x"] == 1281 and b["x"] + b["w"] == 2559 and b["max"] != "0", "and goes back, maximized, when it is plugged in again")
w("click 1700 12 3"); w("key Down"); w("key Return"); time.sleep(.5); c = W(); ok(1280 < c["x"] < 2560 and c["max"] == "0", "its former size is on that monitor too")
w("unplug WMAKER-2"); time.sleep(.4); b = W(); drag(b["x"] + 100, b["y"] - 10, 300, 300); b = W(); w("plug 1920x1200@1.5"); time.sleep(.4); ok((W()["x"], W()["y"]) == (b["x"], b["y"]), "moved in the meantime it stays")
drag(b["x"] + 100, b["y"] - 10, 1700, 200); c = W(); w("unplug WMAKER-2"); w("unplug WMAKER-1"); time.sleep(1.5); ok(not screens() and i in w.wins(), "nothing breaks without any monitor")
w("move 100 100"); w("click 100 100 3"); w("key Escape"); w("exec alacritty"); time.sleep(1.5)
w("plug 1280x800"); w("plug 1920x1200@1.5"); time.sleep(.6); ok(len(screens()) == 2 and (W()["x"], W()["y"]) == (c["x"], c["y"]), "everything is back where it was")
x = new([i]); w(f"close {x['id']}"); w.wait(lambda: x["id"] not in w.wins(), what="close"); w("unplug WMAKER-2"); time.sleep(.4)
w("plug 1600x900"); ok(screens()["WMAKER-2"][:4] == (1280, 0, 1600, 900), "monitor plugged in again")
conf('{ Screens = { "WMAKER-2" = { Position = "0,0"; Scale = "2"; Primary = YES; }; "WMAKER-1" = { Position = "800,0"; }; }; }')
s = screens(); ok(s["WMAKER-2"] == (0, 0, 800, 450, 2.0, True) and s["WMAKER-1"][:2] == (800, 0), "position, scale and main monitor from the settings"); time.sleep(.5); w(f"shot {OUT}/conf.png")
w("move 790 100"); w("rel 30 0"); ok("ptr 820 100" in "\n".join(w("dump")), "relative motion crosses monitors"); w("rel 0 5000"); w("rel -100 0"); ok("ptr 800 799.99" in "\n".join(w("dump")), "pointer stays on the monitors")
conf("{}"); w("unplug WMAKER-2")
# drawers
w("click 1250 30 3"); w("key Down"); w("key Return"); ok("drawer 1 open=true auto=false" in w("dump"), "drawer added")
b = W(); drag(b["x"] + b["w"] - 5, b["y"] + b["h"] + 4, 700, 450); time.sleep(.5); drag(32, 770, 1200, 96); ok(any(l.startswith("dock 1+1 Alacritty") for l in w("dump")), "icon dropped into the drawer"); w(f"shot {OUT}/drawer.png")
w("click 1250 96"); ok("drawer 1 open=false auto=false" in w("dump"), "click folds the drawer"); w(f"shot {OUT}/drawer2.png"); time.sleep(.4)
w("click 1250 96"); ok("drawer 1 open=true auto=false" in w("dump"), "and opens it"); time.sleep(.4)
w("click 1250 96 3"); w("key Down"); w("key Down"); w("key Return"); w("move 400 400"); w("move 401 400"); ok("drawer 1 open=false auto=true" in w("dump"), "drawer closes by itself"); w("move 1250 96"); ok("drawer 1 open=true auto=true" in w("dump"), "and opens under the pointer")
drag(1250, 96, 1250, 224); ok(any(l.startswith("dock 3+1 Alacritty") for l in w("dump")) and any(l.startswith("drawer 3") for l in w("dump")), "drawer moves with its contents")
w.quit(); w = WM(home=home, profile="release"); ok(any(l.startswith("dock 3+1 Alacritty") for l in w("dump")) and any(l.startswith("drawer 3") for l in w("dump")), "drawers survive a restart")
# the dock changes sides
drag(1250, 30, 300, 30); time.sleep(.3); w(f"shot {OUT}/left.png"); ok(w("click 30 30 3") == [] and any(l.startswith("menu") for l in w("dump")), "dock on the left"); w("key Escape"); drag(30, 30, 1000, 30)
# X11
w(f"exec python3 {ROOT}/tests/xapp.py"); x = w.wait(new, what="X11 program", t=15); time.sleep(1); x = new(); X = lambda: w.wins()[x["id"]]
ok(x["x11"] == "true" and x["framed"] == "true", "X11 window gets a frame"); w(f"shot {OUT}/x11.png")
w(f"click {x['x'] + 150} {x['y'] + 55}"); time.sleep(.3); [w(f"key {c}") for c in "hallo"]; w("key Return"); w.wait((home / "x-text").exists, what="typing in X11"); ok((home / "x-text").read_text() == "hallo", "typing reaches X11 programs")
drag(x["x"] + 100, x["y"] - 10, x["x"] + 400, x["y"] + 200); time.sleep(.3); b = X()
w(f"click {b['x'] + 20} {b['y'] + 12}"); time.sleep(.5); n = w.wait(lambda: next((l for l in w("dump") if l.startswith("over")), None), what="X11 menu"); w(f"shot {OUT}/xmenu.png")
o = [int(v) for v in re.findall(r"at (-?\d+),(-?\d+) (\d+)x(\d+)", n)[0]]; ok(-30 <= o[0] - b["x"] <= 2 and 0 <= o[1] - b["y"] < 40, "X11 menu opens below its title, also after moving the window (around it there is a shadow, whose width depends on GTK)")
w(f"click {o[0] + o[2] // 2} {o[1] + o[3] // 2}"); w.wait((home / "menu-Laden").exists, what="X11 menu entry"); ok(not any(l.startswith("over") for l in w("dump")), "entry chosen, menu gone")
time.sleep(.3); drag(b["x"] + 5, b["y"] + b["h"] + 4, b["x"] + 105, b["y"] + b["h"] + 4); time.sleep(.5); c = X(); ok(c["w"] < b["w"] - 60 and abs(c["x"] + c["w"] - b["x"] - b["w"]) <= 1, "left corner resizes X11 windows")
w("exec glxgears"); g = w.wait(lambda: new([x["id"]]), what="glxgears", t=15); time.sleep(1.5); w(f"shot {OUT}/gears.png"); ok(g["x11"] == "true", "glxgears runs")
w(f"click {g['x'] + g['w'] - 5} {g['y'] - 10}"); w.wait(lambda: g["id"] not in w.wins(), what="close X11"); ok(True, "X11 window closes")
# clipboard both ways, with a Wayland terminal
w("exec alacritty"); a = w.wait(lambda: new([x["id"]]), what="alacritty"); time.sleep(.6); a = w.wins()[a["id"]]
(home / "kopieren").write_text("printf '\\033]52;c;aGFsbG8gWDEx\\a'\n"); [w(f"key {c}") for c in "sh"]; w("key space"); [w(f"key {c}") for c in "kopieren"]; w("key Return"); time.sleep(.5)
w(f"activate {x['id']}"); time.sleep(.3); w("key F5"); w.wait((home / "x-paste").exists, what="paste in X11"); ok((home / "x-paste").read_text() == "hallo X11", "clipboard from Wayland to X11")
w("key F6"); time.sleep(.3); w(f"activate {a['id']}"); time.sleep(.3); w("key Control+Shift+v"); time.sleep(.3); w("key Return"); w.wait((home / "vonx11").exists, what="paste from X11"); ok(True, "clipboard from X11 to Wayland")
w(f"close {a['id']}"); w.wait(lambda: a["id"] not in w.wins(), what="close")
# focus follows mouse, snapping, hot corner
conf('{ WindowPlacement = auto; FocusMode = sloppy; WindowSnapping = YES; HotCorners = YES; HotCornerActions = ("touch ecke", None, None, None); DisableClip = YES; }')
w("exec alacritty"); a = w.wait(lambda: new([x["id"]]), what="alacritty"); time.sleep(.6); a = w.wins()[a["id"]]; f = lambda: w("dump")[0]
drag(a["x"] + 100, a["y"] - 10, 900, 400); w(f"activate {x['id']}"); drag(X()["x"] + 100, X()["y"] - 10, 200, 100)
w("move 250 150"); ok(f"Some({x['id']})" in f(), "focus follows the pointer"); w("move 900 450"); ok(f"Some({a['id']})" in f(), "to the next window")
a = w.wins()[a["id"]]; w(f"move {a['x'] + 100} {a['y'] - 10}"); w("down"); w("move 400 400"); w("move 0 400"); w(f"shot {OUT}/snap.png"); w("up"); time.sleep(.5); a = w.wins()[a["id"]]; ok(a["x"] == 1 and 560 < a["w"] < 620 and a["h"] > 740, "window snaps to the left half")
w("move 0 0"); w.wait((home / "ecke").exists, what="hot corner"); ok(True, "hot corner starts its command")
w.quit(); log = (home / "log").read_text(); assert "panicked" not in log, log[-3000:]
print(len(done), "checks passed"); shutil.rmtree(home)
