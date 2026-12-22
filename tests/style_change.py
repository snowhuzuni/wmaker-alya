"""Nothing of the old theme stays behind when another one is chosen from the menu. Usage: python3 tests/style_change.py PICTURE_DIR"""
import ast, sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
w = WM(profile="release", size="1920x1080"); conf = w.tmp / "GNUstep/Defaults/WindowMaker"
def ok(c, what):
    global n
    assert c, what + "\n" + conf.read_text()
    n += 1; print("ok", what, flush=True)
def menus(): return [(int(m[2]), int(m[3]), int(m[4]), int(m[5]), ast.literal_eval(m[6])) for l in w("dump") if (m := re.match(r'menu "(.*?)" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l))]
def choose(*names):
    w("click 900 60 3"); time.sleep(.4)
    for name in names:
        x, y, h, r, items = next(m for m in menus() if name in m[4]); w(f"click {x + 30} {y + h + r * items.index(name) + r // 2}"); time.sleep(.5)
    w("key Escape"); w("move 5 700"); time.sleep(1)
def frame():
    """colour of the window's outermost pixel column"""
    w(f"shot {OUT}/wechsel.png"); i = Image.open(OUT / "wechsel.png").convert("RGB"); q = next(iter(w.wins().values()))
    return [i.getpixel((q["x"] - d, q["y"] + q["h"] // 2)) for d in (2, 1, 0)]
w(f"exec {w.bin}/wprefs --page expert"); w.wait(w.wins, what="wprefs"); time.sleep(1)
LOOK = ("Erscheinungsbild", "Styles", "Interlace")
choose(*LOOK); before = frame()
for t in ("Matrix", "Weihnachten"):
    choose("Erscheinungsbild", "Themes", t); ok(frame() != before, f"{t} has a frame of its own"); choose(*LOOK); ok(frame() == before, f"no frame of {t} is left in Interlace")
choose("Erscheinungsbild", "Styles", "Catppuccin Mocha"); ok('FrameSelectedBorderColor = "#cba6f7"' in conf.read_text(), "Catppuccin sets its own"); choose("Erscheinungsbild", "Themes", "Default")
ok(not re.search(r"#cba6f7|#313244|#181825|#cdd6f4", conf.read_text()), "no colour of Catppuccin is left in Default")
w.quit(); shutil.rmtree(w.tmp); print(n, "passed")
