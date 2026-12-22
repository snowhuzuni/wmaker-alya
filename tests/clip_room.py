"""Windows leave room for the Clip when its menu says so. Usage: python3 tests/clip_room.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
(D / "WindowMaker").write_text('{ MaximizeKey = "Mod4+M"; LHMaximizeKey = "Mod4+H"; WindowPlacement = auto; }')
def launch():
    global w
    w = WM(profile="release", home=home)
def line(s): return next(l for l in w("dump") if l.startswith(s))
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1000:]
    n += 1; print("ok", what, flush=True)
def area(): return tuple(map(int, re.findall(r"-?\d+", line("clipkeep").split("area")[1])))
def clip(): return tuple(map(int, re.findall(r"-?\d+", line("clipstate").split("at=")[1])))
def term(a): w(f"exec alacritty --class {a}"); w.wait(lambda: win(a), 15, a); time.sleep(.6)
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def span(a): v = win(a); return v["x"] - 1, v["x"] + v["w"] + 1, v["y"] + v["h"] + 1
def toggle(shot=""):
    "the entry before the lock, which is the last one"
    x, y = clip(); w(f"click {x + 32} {y + 32} 3"); time.sleep(.3)
    if shot: w(f"shot {OUT}/{shot}.png")
    w("key Up"); w("key Up"); w("key Return"); time.sleep(.5)
def drag(a, b): w(f"move {a[0]} {a[1]}"); w("down"); w(f"move {a[0] + 9} {a[1] + 9}"); w(f"move {b[0]} {b[1]}"); time.sleep(.1); w("up"); time.sleep(.6)
def move(x, y): c = clip(); drag((c[0] + 32, c[1] + 32), (x + 32, y + 32))
launch(); term("eins"); w("key Mod4+m"); time.sleep(.6)
ok(area() == (0, 0, 1216, 800) and span("eins")[:2] == (0, 1216), "at first only the dock counts")
toggle("menue"); w(f"shot {OUT}/an.png"); ok(area() == (64, 0, 1152, 800) and span("eins")[:2] == (64, 1216), "switched on, a maximized window makes room at once")
w("key Mod4+m"); time.sleep(.5); v = win("eins"); ok(v["w"] < 1100, "and still returns to its old size")
w("key Mod4+h"); time.sleep(.5); ok(span("eins")[:2] == (64, 640), "half of the rest for half a monitor"); w("key Mod4+m"); time.sleep(.5)
w("key Mod4+f"); time.sleep(.6); v = win("eins"); ok((v["x"], v["w"]) == (0, 1280), "fullscreen still covers everything"); w("key Mod4+f"); time.sleep(.6); ok(span("eins")[:2] == (64, 1216), "and back")
term("zwei"); ok(span("zwei")[0] == 64, "a new window opens beside it"); w(f"close {win('zwei')['id']}"); time.sleep(.5)
w.quit(); launch(); ok(area() == (64, 0, 1152, 800), "kept after a restart")
term("eins"); w("key Mod4+m"); time.sleep(.6)
move(1216 - 64, 300); ok(area() == (0, 0, 1152, 800) and span("eins")[:2] == (0, 1152), "dragged beside the dock, the strip is there")
move(500, 736); ok(area() == (0, 0, 1216, 736) and 726 <= span("eins")[2] <= 736, "at the lower edge it is below"); w(f"shot {OUT}/unten.png")
move(500, 300); ok(area() == (0, 0, 1216, 800), "in the middle there is no strip")
move(0, 0); ok(area() == (64, 0, 1152, 800), "back in the corner")
w(f"exec {w.bin}/wmclock"); w(f"exec {w.bin}/wmram"); w.wait(lambda: sum(l.startswith("dock ") for l in w("dump")) >= 2, what="dockapps"); time.sleep(.6)
for i in (1, 2): drag((1248, 64 * 1 + 14 if i == 1 else 64 * 2 + 14), (64 * i + 32, 32))
print(*[l for l in w("dump") if l.startswith(("clip", "dock "))], sep="\n"); w(f"shot {OUT}/reihe.png")
ok(area() == (0, 64, 1216, 736) and span("eins")[0] == 0, "a row of icons along the top: the strip is above")
w("click 32 32 1"); w("click 32 32 1"); time.sleep(.6); ok("open=false" in line("clipstate") and area() == (64, 0, 1152, 800), "folded, only the Clip itself counts")
toggle(); ok(area() == (0, 0, 1216, 800) and span("eins")[:2] == (0, 1216), "switched off all is as before")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
