"""Search in the preferences. Usage: python3 tests/find.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0; RED = (0xb0, 0x20, 0x20)
w = WM(profile="release", size="800x600"); conf = w.tmp / "GNUstep/Defaults/WindowMaker"
w(f"exec {w.bin}/wprefs"); q = w.wait(lambda: next((x for x in w.wins().values() if x["app"] == "WPrefs"), None)); time.sleep(.8)
def ok(c, what):
    global n
    assert c, what; n += 1; print("ok", what, flush=True)
def typ(s):
    for c in s: w("key " + {" ": "space"}.get(c, c))
    time.sleep(.4)
def pic(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB").crop((q["x"], q["y"], q["x"] + 790, q["y"] + 520))
def red(i): return [(x, y) for y in range(84, 480) for x in range(790) if i.getpixel((x, y)) == RED]
def save(): w(f"click {q['x'] + 588} {q['y'] + 497}"); time.sleep(.5); return conf.read_text() if conf.exists() else ""
typ("dark mode"); pic("suche"); w("key Return"); time.sleep(.4); i = pic("dunkel"); r = red(i); ok(r and 380 < r[0][1] < 402, "typing finds the dark mode in English, the setting is framed")
w(f"click {q['x'] + 300} {q['y'] + 497}"); time.sleep(.3); ok(not red(pic("weg")), "the next click removes the frame")
w(f"click {q['x'] + 560} {q['y'] + 72}"); typ("freesync"); w(f"click {q['x'] + 60} {q['y'] + 84 + 34 + 10}"); time.sleep(.4); r = red(pic("freesync")); ok(r, "with the mouse")
x, y = r[0]; w(f"click {q['x'] + x + 12} {q['y'] + y + 14}"); ok("AdaptiveSync = NO" in save(), "and the setting found works")
typ("close window"); w("key Return"); time.sleep(.4); ok(red(pic("taste")), "rows of lists are found too"); w("key Escape")
typ("qqqq"); pic("nichts"); w("key Escape"); time.sleep(.3); ok(not red(pic("ende")), "Escape ends the search")
w.quit(); print(n, "passed")
