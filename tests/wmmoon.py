"""The moon dockapp at fixed times. Usage: python3 tests/wmmoon.py PICTURE_DIR"""
import calendar, sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
at = lambda *d: calendar.timegm((*d, 0))
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (w.tmp / "log").read_text()[-1000:]
    n += 1; print("ok", what, flush=True)
def pos(): return next(((1216, 64 * int(m[1])) for l in w("dump") if (m := re.match(r"dock (\d+) dockapp.wmmoon ", l))), None)
def pop(): return next((tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))), None)
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def tile(name): x, y = pos(); i = shot("t").crop((x, y, x + 64, y + 64)); i.resize((384, 384), Image.NEAREST).save(OUT / f"{name}.png"); return i
def pane(name): x, y, a, b = pop(); return shot(name).crop((x, y, x + a, y + b))
def light(i, box): return sum(i.crop(box).convert("L").tobytes())
L, R = (14, 8, 31, 44), (33, 8, 50, 44)
def click(b=1): x, y = pos(); w(f"click {x + 32} {y + 25} {b}")
def start(t, home=None, **k):
    global w
    w = WM(profile="release", home=home, extra={"TZ": "Europe/Berlin"}, **k); time.sleep(1.5); w(f"exec {w.bin}/wmmoon" + (f" --time {t}" if t else "")); w.wait(pos, what="moon"); w("move 600 700"); w.wait(lambda: light(tile("t2"), (0, 0, 64, 64)) > 3000, what="picture"); assert len(w.wins()) == 1, "started twice"
def menu(up):
    click(3); x, y, a, h = w.wait(pop, what="menu"); time.sleep(.3); shot("menue"); w(f"click {x + 20} {y + h - 10 - up * 23}"); w.wait(lambda: not pop(), what="menu closed"); time.sleep(.5); w("move 600 700")
def saved(): f = w.tmp / "GNUstep/Defaults/wmmoon"; return f.read_text() if f.exists() else ""
def wakes(t=4):
    p = next(p for p in filter(str.isdigit, os.listdir("/proc")) if comm(p) == "wmmoon" and str(w.tmp) in env(p)); f = lambda: sum(int(l.split()[1]) for k in os.listdir(f"/proc/{p}/task") for l in open(f"/proc/{p}/task/{k}/status") if l.startswith("voluntary"))
    v = f(); time.sleep(t); return (f() - v) / t
def comm(p):
    try: return open(f"/proc/{p}/comm").read().strip()
    except OSError: return ""
def env(p):
    try: return open(f"/proc/{p}/environ", errors="replace").read()
    except OSError: return ""
for name, t, f in (("vollmond", at(2026, 12, 24, 1, 28), lambda l, r: l > 8e4 and r > 8e4), ("neumond", at(2026, 12, 9, 0, 52), lambda l, r: l < 3e4 and r < 3e4), ("zunehmend", at(2026, 12, 17, 5, 40), lambda l, r: r > 2 * l), ("abnehmend", at(2026, 12, 30, 19, 0), lambda l, r: l > 2 * r)):
    start(t); i = tile(name); l, r = light(i, L), light(i, R); ok(f(l, r), f"{name}: left {l}, right {r}")
    w.quit()
start(at(2026, 12, 20, 14, 30))
tile("heute"); v = wakes(); ok(v < 6, f"it rests between the stars ({v:.1f} wakeups per second)")
click(); p = w.wait(pop, what="month"); ok(p[0] >= 0 and p[0] + p[2] <= 1216 and p[1] >= 0 and p[1] + p[3] <= 800, f"a click unfolds the month {p}"); w("move 600 700"); time.sleep(.3); a = pane("monat")
w(f"move {p[0] + 60} {p[1] + 90}"); w("wheel 1"); time.sleep(.3); b = pane("januar"); ok(a.tobytes() != b.tobytes(), "the wheel shows the next month")
w(f"click {p[0] + 10} {p[1] + 10}"); time.sleep(.3); ok(pane("x").tobytes() == a.tobytes(), "the left arrow goes back"); w("key Escape"); w.wait(lambda: not pop(), what="folded"); ok(True, "Escape folds it")
i = tile("nord"); l, r = light(i, L), light(i, R); menu(1); ok("South = YES" in saved(), "the menu knows the south"); i = tile("sued"); ok(l < r and light(i, L) > light(i, R), "there the moon stands on its head"); menu(1); ok("South = NO" in saved(), "and back")
ok(len({tile("t").tobytes() for _ in range(8) if not time.sleep(.5)}) > 1, "the stars twinkle"); menu(0); ok("Animation = NO" in saved() and len({tile("t").tobytes() for _ in range(8) if not time.sleep(.5)}) == 1, "unless switched off"); v = wakes(); ok(v < 1, f"then it sleeps ({v:.1f} wakeups per second)"); w.quit()
start(at(2026, 12, 20, 14, 30))
for a, b in ((3, 1), (1, 3), (3, 1)): click(a); time.sleep(.35); click(b); time.sleep(.35); w("key Escape"); time.sleep(.2)
ok(pos() and w.wins() and "rotocol error" not in (w.tmp / "log").read_text(), "menu and month at once do not end it"); w.quit()
start(0, lang="en_US.UTF-8"); click(); w.wait(pop, what="month"); time.sleep(.3); pane("english"); ok(True, "with the time of now, in English"); w.quit()
print(n, "passed")
