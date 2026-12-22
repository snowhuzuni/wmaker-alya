"""Fullscreen with a translucent window: the wallpaper stays visible. Usage: python3 tests/fullscreen_clear.py PICTURE_DIR"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = bad = 0
w = WM(profile="release", size="1280x800")
def ok(c, what):
    global n, bad
    n += 1; bad += not c; print("ok" if c else "FEHLER", what, flush=True)
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def shot(name):
    w(f"shot {OUT}/{name}.png"); time.sleep(.3); return Image.open(OUT / f"{name}.png").convert("RGB")
def term(app, opacity):
    c = w.tmp / f"{app}.toml"; c.write_text(f'[window]\nopacity = {opacity}\n[colors.primary]\nbackground = "#000000"\n')
    w(f"exec alacritty --config-file {c} --class {app} -e sleep 600"); w.wait(lambda: win(app) and win(app)["w"] > 100, 15, app); time.sleep(.8)
conf = w.tmp / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True, exist_ok=True)
conf.write_text('{ WorkspaceBack = (solid, "#c02020"); }'); time.sleep(1.5)
P = (640, 700); bare = shot("leer").getpixel(P); print("wallpaper", bare); ok(bare[0] > 150, "red wallpaper")
term("klar", 0.5); w("key Mod4+f"); time.sleep(.8); p = shot("klar").getpixel(P); ok(win("klar")["full"] == "true", "fullscreen")
ok(abs(p[0] - bare[0] / 2) < 12 and p[1] < 40, f"the wallpaper shines through {p}")
q = Image.open(OUT / "klar.png").convert("RGB"); ok(len({q.getpixel((x, y)) for x in (1250, 30) for y in (300, 500, 770)}) == 1, "dock and clip stay hidden")
w("key Mod4+f"); time.sleep(.6)
term("dicht", 1.0); w("key Mod4+f"); time.sleep(.8); p = shot("dicht").getpixel(P); ok(p == (0, 0, 0), f"an opaque one stays as it is {p}")
w("key Mod4+f"); time.sleep(.5); term("steam_app_1", 0.5); w("key Mod4+f"); time.sleep(.8); p = shot("spiel").getpixel(P); ok(abs(p[0] - 39) < 4 and abs(p[2] - 58) < 4, f"nothing is drawn behind a game, only the plain ground {p}")
w.quit(); print(n - bad, "von", n); sys.exit(bool(bad))
