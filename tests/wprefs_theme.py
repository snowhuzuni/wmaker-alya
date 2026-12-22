"""WPrefs in the colours of the theme, easy to read even in black ones. Usage: python3 tests/wprefs_theme.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
root = pathlib.Path(__file__).resolve().parent.parent
def ok(c, what):
    global n
    assert c, what; n += 1; print("ok", what, flush=True)
luma = lambda p: (p[0] * 3 + p[1] * 6 + p[2]) // 10
for t in (None, "Styles/Interlace", "Themes/Matrix", "Themes/Weihnachten", "Themes/Pastel"):
    w = WM(profile="release", size="1000x700"); conf = w.tmp / "GNUstep/Defaults/WindowMaker"; name = t.split("/")[1] if t else "grau"
    app = lambda: next((x for x in w.wins().values() if x["app"] == "WPrefs"), None)
    if t:
        w(f"theme {root / 'assets' / (t + '.style')}"); w.wait(lambda: conf.exists() and "MenuTextBack" in conf.read_text(), what="theme")
    def pic(p):
        q = app(); w(f"shot {OUT}/{name}-{p}.png"); return Image.open(OUT / f"{name}-{p}.png").convert("RGB").crop((q["x"], q["y"], q["x"] + q["w"], q["y"] + q["h"]))
    w(f"exec {w.bin}/wprefs"); w.wait(app, what="wprefs"); w.wait(lambda: len(pic("fokus").getcolors(1 << 20) or []) > 200, what="picture")
    i = pic("fokus"); cols = i.getcolors(1 << 20); back = max(cols)[1]; b = luma(back)
    ok((back == (170, 170, 170)) == (t is None), f"{name}: plate {back}")
    ok(b >= 45, f"{name}: the plate is not black")
    seen = [luma(p) for c, p in cols if c > 150]; ok(min(seen) <= b - 25 and max(seen) >= b + 10, f"{name}: hollows and edges differ from it")
    q = app(); w(f"click {q['x'] + 365} {q['y'] + 30}"); time.sleep(.5); pic("tasten"); w.quit()
print(n, "passed")
