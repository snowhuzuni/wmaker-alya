"""A click on wmclock unfolds a calendar. Usage: python3 tests/clock_calendar.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (w.tmp / "log").read_text()[-1000:]
    n += 1; print("ok", what, flush=True)
def pop(): return next((tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))), None)
def pos(): return next((tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"(?:dock|clip) \S+ dockapp.wmclock .*pos=Some\(\((-?\d+), (-?\d+)\)\)", l))), None)
def tile(): x, y = pos(); w(f"click {x + 32} {y + 32}"); time.sleep(.5)
def pic(name):
    w("move 600 700"); time.sleep(.25); w(f"shot {OUT}/{name}.png"); x, y, a, b = pop(); return Image.open(f"{OUT}/{name}.png").convert("RGB").crop((x, y, x + a, y + b))
for lang in ("de_DE.UTF-8", "en_US.UTF-8"):
    w = WM(profile="release", lang=lang); w(f"exec {w.bin}/wmclock"); w.wait(pos, what="clock"); time.sleep(.6); l = lang[:2]
    tile(); p = w.wait(pop, 4, "calendar"); ok(p[0] >= 0 and p[0] + p[2] <= 1216 and p[1] >= 0, f"{l}: it unfolds beside the dock {p}"); a = pic(f"kalender-{l}")
    if l == "en": w.quit(); break
    w(f"move {p[0] + 60} {p[1] + 90}"); w("wheel 1"); time.sleep(.3); b = pic("weiter"); ok(a.tobytes() != b.tobytes(), "the wheel shows the next month")
    w(f"move {p[0] + 60} {p[1] + 90}"); w("wheel -1"); time.sleep(.3); ok(pic("x").tobytes() == a.tobytes(), "and back")
    w(f"click {p[0] + p[2] - 10} {p[1] + 10}"); time.sleep(.3); ok(pic("x").tobytes() == b.tobytes(), "so does the right arrow"); w(f"click {p[0] + 10} {p[1] + 10}"); w(f"click {p[0] + 10} {p[1] + 10}"); time.sleep(.3); c = pic("zurueck"); ok(c.tobytes() not in (a.tobytes(), b.tobytes()), "the left one goes back")
    w(f"click {p[0] + p[2] // 2} {p[1] + 10}"); time.sleep(.3); ok(pic("x").tobytes() == a.tobytes(), "its name leads to today")
    for k in ("Down", "Right", "Up", "Left"): w(f"key {k}")
    time.sleep(.3); ok(pic("x").tobytes() == a.tobytes(), "the arrow keys walk in a circle"); w("key Escape"); time.sleep(.4); ok(not pop(), "Escape folds it")
    tile(); ok(pop(), "open again"); tile(); ok(not pop(), "a second click folds it"); time.sleep(.3); tile(); ok(pop(), "a third one unfolds it")
    w("click 600 700"); time.sleep(.4); ok(not pop(), "a click elsewhere folds it"); tile(); ok(pop(), "and it comes back with one click"); w("key Escape"); time.sleep(.3)
    x, y = pos(); w(f"click {x + 32} {y + 32} 3"); time.sleep(.4); ok(not pop(), "the right button still has the menu of the dock"); w("key Escape")
    w(f"move {x + 32} {y + 32}"); w("down"); w(f"move {x + 20} {y + 33}"); time.sleep(.1); w(f"move {x + 32} {y + 64 * 3}"); time.sleep(.1); w("up"); time.sleep(.4); ok(not pop() and pos()[1] > y, "dragging it in the dock is no click")
    w.quit()
w = WM(profile="release"); w(f"exec {w.bin}/wmclock -exe 'touch {w.tmp}/ran'"); w.wait(pos, what="clock"); time.sleep(.6); tile(); ok((w.tmp / "ran").exists() and not pop(), "with -exe the click belongs to that program"); w.quit()
print(n, "passed")
