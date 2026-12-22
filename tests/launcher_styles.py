"""The launcher in every style that is shipped. Writes one sheet with all of them. Usage: python3 tests/launcher_styles.py PICTURE_DIR"""
import sys
from PIL import Image, ImageDraw
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
w = WM(profile="release", size="800x600"); conf = w.tmp / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True, exist_ok=True)
styles = sorted((ROOT / "assets/Styles").glob("*.style")) + sorted((ROOT / "assets/Themes").glob("*.style")); sheet = []
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
lum = lambda c: sum(a * (v / 255) ** 2.2 for a, v in zip((.2126, .7152, .0722), c))
for s in styles:
    conf.write_text(s.read_text()); time.sleep(1.3); w("key Mod4+space"); time.sleep(.5); w("key e"); time.sleep(.9); i = shot("stil").crop((190, 110, 610, 490))
    w("key Escape"); w("key Escape"); assert not any(l.startswith("launcher") for l in w("dump"))
    d = ImageDraw.Draw(i); d.rectangle((0, 366, 420, 380), "white"); d.text((6, 367), s.parent.name + "/" + s.stem, "black"); sheet.append((s, i))
    # search field: text against its ground
    px = i.crop((14, 44, 120, 62)).getcolors(9999); bg = max(px)[1]; con = max((max(lum(bg), lum(c)) + .05) / (min(lum(bg), lum(c)) + .05) for _, c in px); n += 1
    print("ok " if con > 3 else "SCHWACH", s.stem, f"{con:.1f}", flush=True)
W = 5; o = Image.new("RGB", (W * 424, (len(sheet) + W - 1) // W * 384))
for k, (_, i) in enumerate(sheet): o.paste(i, (k % W * 424, k // W * 384))
o.save(OUT / "stile.png"); next(i for s, i in sheet if s.stem == "Interlace").save(OUT / "interlace.png")
# a change while it is open
w("key Mod4+space"); time.sleep(.5); a = shot("a"); conf.write_text(styles[0].read_text()); time.sleep(1.5); assert a.tobytes() != shot("b").tobytes(); print("ok  a new style applies at once"); w.quit(); shutil.rmtree(w.tmp); print(n + 1, "checked")
