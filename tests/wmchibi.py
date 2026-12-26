"""The pixel companion. Usage: python3 tests/wmchibi.py PICTURE_DIR"""
import ast, sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (w.tmp / "log").read_text()[-1000:]
    n += 1; print("ok", what, flush=True)
def pos(): return next(((1216, 64 * int(m[1])) for l in w("dump") if (m := re.match(r"dock (\d+) dockapp.wmchibi ", l))), None)
def pops(): return [tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))]
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def tile(name): x, y = pos(); i = shot("t").crop((x, y, x + 64, y + 64)); i.resize((384, 384), Image.NEAREST).save(OUT / f"{name}.png"); return i
def click(b=1): x, y = pos(); w(f"click {x + 32} {y + 25} {b}")
def cheers(i):
    "1 while no hand is on the keyboard: then they are up in the air"
    b = i.crop((10, 50, 54, 60)).tobytes(); return int(not any(b[k:k + 3] in (b"\xfe\xe2\xd6", b"\xf6\xdc\xd8", b"\xda\xae\x98", b"\xe4\xbc\xc0", b"\xc0\x90\x80") for k in range(0, len(b), 3)))
def saved(): f = w.tmp / "GNUstep/Defaults/wmchibi"; return f.read_text() if f.exists() else ""
def choose(row, sub=None, name="menue"):
    # Rows are 23 high; the title comes first.
    click(3); x, y, a, h = w.wait(lambda: pops() and pops()[0], what="menu"); time.sleep(.2)
    top = h - 2 - 5 * 23; at = y + 1 + top + row * 23 + 11
    w(f"move {x + 20} {at - 4}"); w(f"move {x + 20} {at}")
    if sub is not None:
        w.wait(lambda: len(pops()) > 1, what="submenu"); time.sleep(.2); shot(name); q = next(p for p in pops() if p[:2] != (x, y)); rows = {0: 13, 1: 7, 2: 13}[row]
        x, at = q[0], q[1] + 1 + (q[3] - 2 - rows * 23) + sub * 23 + 11; w(f"move {x + 20} {at - 3}")
    w(f"click {x + 20} {at}"); w.wait(lambda: not pops(), what="menu closed"); time.sleep(.4); w("move 600 700")
def cpu(t=4):
    def used():
        for p in filter(str.isdigit, os.listdir("/proc")):
            try:
                if open(f"/proc/{p}/comm").read().strip() == "wmchibi" and str(w.tmp) in open(f"/proc/{p}/environ", errors="replace").read(): return sum(map(int, open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[11:13]))
            except OSError: pass
    a = used(); time.sleep(t); return (used() - a) / t
w = WM(profile="release"); time.sleep(1.5); w(f"exec {w.bin}/wmchibi --hour 20"); w.wait(pos, what="tile"); w("move 600 700"); time.sleep(.5)
a = tile("alya"); ok(len(a.getcolors(4096)) > 20 and len(w.wins()) == 1, "she sits in the dock")
ok(len({tile("t").tobytes() for _ in range(5) if not time.sleep(.3)}) > 1, "she moves"); c = cpu(); ok(c < 8, f"and needs {c:.1f} % of a core")
click(1); w("move 600 700"); time.sleep(.9); a = tile("jubel"); ok(not pops() and cheers(a) > 0, "a left click makes her cheer"); time.sleep(4); ok(cheers(tile("t")) == 0, "for four seconds")
click(2); w.wait(pops, what="menu"); ok(len(pops()) == 1 and pops()[0][2] < 300, "a middle click opens the menu, too"); w("key Escape"); w.wait(lambda: not pops(), what="menu closed")
for i, f in enumerate(("Alya", "Elfin", "ElfinDeusEx", "ElfinXmas", "ElfinXmas2", "ElfinTanker", "ElfinGoggles", "ElfinTan", "ElfinTanDeusEx", "ElfinTanXmas", "ElfinTanXmas2", "ElfinTanTanker", "ElfinTanGoggles")):
    choose(0, i, "menue-figur"); tile(f.lower()); ok(f"Figure = {f}" in saved(), f"the menu chooses {f}")
for i, s in enumerate(("Auto", "Office", "Bunker", "Winter", "BladeRunner", "NightCity", "KV1")):
    choose(1, i, "menue-szene"); tile("szene-" + s.lower()); ok(f"Place = {s}" in saved(), f"the menu chooses {s}")
seen = set()
for i, s in enumerate(("Auto", "Neutral", "Smile", "Happy", "Wink", "Proud", "Focus", "Curious", "Tricky", "Surprised", "Annoyed", "Sad", "Shy")):
    if i in (0, 2, 8, 10, 12): choose(2, i, "menue-gesicht"); seen.add(tile("gesicht-" + s.lower()).tobytes()); ok(f"Face = {s}" in saved(), f"the menu chooses {s}")
ok(len(seen) == 5, "every face looks different")
choose(3); click(1); w("move 600 700"); time.sleep(.5); ok(cheers(tile("t")) > 0, "she cheers without motion, too"); time.sleep(4.3); ok(cheers(tile("t")) == 0, "and stops"); ok("Animation = NO" in saved() and len({tile("t").tobytes() for _ in range(5) if not time.sleep(.3)}) == 1, "she can sit still"); c = cpu(); ok(c < .5, f"then she needs {c:.1f} %")
w.quit()
# From the menu, as the user does it: Dockapps, category, entry
def menus(): return [(int(m[1]), int(m[2]), int(m[3]), int(m[4]), ast.literal_eval(m[5])) for l in w("dump") if (m := re.match(r'menu ".*" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l))]
def pick(text):
    x, y, o, h, r = next(m for m in reversed(menus()) if any(text in i for i in m[4]))
    i = next(i for i, t in enumerate(r) if text in t); w(f"click {x + 20} {y + o + i * h + h // 2}"); time.sleep(.2)
w = WM(profile="release"); time.sleep(1.5)
w("click 600 400 3"); time.sleep(.3); pick("Dockapps"); pick("Verschiedenes"); ok(any("wmchibi" in i for m in menus() for i in m[4]), "the Dockapps menu lists her"); shot("dockapps-menue")
pick("wmchibi"); w.wait(pos, what="tile from the menu"); w("click 60 700"); ok(not menus(), "the menu is gone"); w("move 600 700"); time.sleep(.8); shot("aus-dem-menue"); ok(len(tile("t").getcolors(4096)) > 20, "and starts her in the dock")
def running(): return "dockapp.wmchibi" in [x["app"] for x in w.wins().values()]
ok(running(), "she runs"); click(3); w.wait(pops, what="menu"); time.sleep(.3); shot("menue-beenden"); w("key Escape"); w.wait(lambda: not pops(), what="menu closed")
x, y = pos(); click(3); px, py, a, h = w.wait(lambda: pops() and pops()[0], what="menu"); time.sleep(.2); at = py + 1 + h - 2 - 12; w(f"move {px + 20} {at - 4}"); w(f"click {px + 20} {at}"); w.wait(lambda: not running(), what="end")
w("move 600 700"); time.sleep(.5); shot("beendet"); ok(True, "the menu ends her"); ok(pos() == (x, y), "her place in the dock stays")
w(f"click {x + 30} {y + 30}"); w(f"click {x + 30} {y + 30}"); w.wait(running, what="start again"); ok(True, "a double click there brings her back")
w.quit(); print(n, "passed")
