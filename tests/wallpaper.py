"""Browsing for a wallpaper. Usage: python3 tests/wallpaper.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); pics = home / "Bilder"
for p, c in (("Urlaub/2025/Strand am Abend.png", "orange"), ("Urlaub/Berge.png", "green"), ("Katze.png", "purple"), ("Zeug/kaputt.png", None), ("Wallpapers/Sammelbild.png", "navy")):
    f = pics / p; f.parent.mkdir(parents=True, exist_ok=True); Image.new("RGB", (640, 400), c).save(f) if c else f.write_text("kein Bild")
(home / ".config").mkdir(); (home / ".config/user-dirs.dirs").write_text('XDG_DOWNLOAD_DIR="$HOME/Downloads"\nXDG_PICTURES_DIR="$HOME/Bilder"\n'); (home / "Downloads").mkdir()
w = WM(profile="release", size="1280x800", home=home); conf = home / "GNUstep/Defaults/WindowMaker"
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + (conf.read_text() if conf.exists() else ""); n += 1; print("ok", what, flush=True)
def menu(): return [l for l in w("dump") if l.startswith("menu ")]
def pick(t):
    m = next(m for m in (re.match(r'menu ".*" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l) for l in reversed(menu())) if m and t in m[5]); rows = re.findall(r'"((?:[^"\\]|\\.)*)"', m[5]); w(f"click {int(m[1]) + 40} {int(m[2]) + int(m[3]) + rows.index(t) * int(m[4]) + int(m[4]) // 2}"); time.sleep(.3)
def typ(s):
    for c in s: w("key " + {" ": "space"}.get(c, c))
    time.sleep(.6)
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def find(name, rgb):  # middle of the first area in this colour within the panel
    i = shot(name); return next(((x + 20, y + 20) for y in range(150, 620, 4) for x in range(300, 950, 4) if i.getpixel((x, y)) == rgb), None)
w("click 600 500 3"); time.sleep(.3); pick("Erscheinungsbild"); pick("Hintergrundbild…"); time.sleep(1); ok("panel true" in w("dump")[0], "the chooser opens"); shot("sammlung")
shot("sammlung"); top = 157
bw = 680 // 5; bx = lambda k: 290 + 10 + bw * k + 40
w(f"click {bx(2)} {top}"); time.sleep(.8); cat = find("bilder", (128, 0, 128)); ok(cat, "the pictures folder with its pictures"); ok("Katze" not in (conf.read_text() if conf.exists() else ""), "opening a folder changes nothing")
w(f"click {cat[0]} {cat[1]}"); time.sleep(1.3); ok("Bilder/Katze.png" in conf.read_text(), "a click takes the picture")
typ("strand"); s = find("suche", (255, 165, 0)); ok(s, "the search looks into the folders below"); w(f"click {s[0]} {s[1]}"); time.sleep(1.3); ok("Urlaub/2025/Strand am Abend.png" in conf.read_text(), "a found picture can be taken"); shot("gefunden")
w("key Escape"); time.sleep(.6); ok("panel true" in w("dump")[0] and find("wieder", (128, 0, 128)), "Escape empties the search first")
w("click 380 300"); time.sleep(.8); ok(find("urlaub", (0, 128, 0)), "a click opens a folder"); w("key BackSpace"); time.sleep(.8); ok(find("hoch", (128, 0, 128)), "Backspace goes up")
w(f"click {bx(0)} {top}"); time.sleep(.5); typ("sammelb"); ok(find("sammlung2", (0, 0, 128)), "the collection can be searched too")
w("key Escape"); w("key Escape"); time.sleep(.3); ok("panel false" in w("dump")[0], "and closed")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
