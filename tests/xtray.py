"""Old tray icons (XEmbed, here from Java) in wmsystemtray, and the XDG autostart. Needs a JDK. Usage: python3 tests/xtray.py PICTURE_DIR"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
subprocess.run(["javac", "-d", home, ROOT / "tests/XTray.java"], check=True)
own, sys_ = home / ".config/autostart", home / "xdg/autostart"; own.mkdir(parents=True); sys_.mkdir(parents=True)
def entry(d, name, text): (d / f"{name}.desktop").write_text(f"[Desktop Entry]\nType=Application\nName=x\n{text}\n")
entry(sys_, "updater", f'Exec=/bin/sh -c "sleep 1 && touch {home}/lief-updater"\nNoDisplay=true')
entry(sys_, "kde", f"Exec=touch {home}/lief-kde\nOnlyShowIn=KDE;")
entry(sys_, "aus", f"Exec=touch {home}/lief-aus"); entry(own, "aus", "Exec=x\nHidden=true")
def launch(conf="{}"):
    global w
    (D / "WindowMaker").write_text(conf)
    w = WM(profile="release", home=home, extra={"WMAKER_TEST_AUTOSTART": "1", "XDG_CONFIG_DIRS": home / "xdg"})
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def log(): f = home / "xtray.log"; return f.read_text() if f.exists() else ""
def red():
    w(f"shot {OUT}/kachel.png"); i = Image.open(OUT / "kachel.png").convert("RGB").crop((1216, 64, 1280, 128))
    return [(x, y) for y in range(64) for x in range(64) if i.getpixel((x, y))[0] > 180 and i.getpixel((x, y))[1] < 80]
launch(); lief = lambda: sorted(f.name for f in home.glob("lief-*"))
w.wait(lief, 8, "autostart"); time.sleep(.5); ok(lief() == ["lief-updater"], "autostart: the updater runs, what is for KDE or switched off does not")
(home / "lief-updater").unlink()
w(f"exec java -cp {home} XTray"); w.wait(lambda: "supported" in log(), 20, "Java"); ok("supported false" in log(), "without the dockapp there is no tray"); (home / "xtray.log").unlink()
w(f"exec {w.bin}/wmsystemtray"); w.wait(lambda: any(l.startswith("dock ") for l in w("dump")), 8, "dockapp"); time.sleep(1)
w(f"exec java -cp {home} XTray"); w.wait(lambda: "added" in log(), 20, "icon"); w.wait(red, 5, "icon in the tile"); p = red()
ok("supported true" in log() and len(p) > 400, f"the icon of a Java program is in the tile, {len(p)} pixels"); ok(not w.wins() or all(v["dockapp"] == "true" for v in w.wins().values()), "and nowhere else")
x, y = 1216 + p[len(p) // 2][0], 64 + p[len(p) // 2][1]
w(f"click {x} {y} 1"); w.wait(lambda: "click 1" in log(), 5, "click"); ok(f"click 1 {x} " in log(), "a click arrives, with its place: " + log().splitlines()[-1])
w(f"click {x} {y} 3"); o = w.wait(lambda: next((l for l in w("dump") if l.startswith("over")), None), 5, "menu"); time.sleep(.5); w(f"shot {OUT}/menue.png")
ox, oy, ow, oh = map(int, re.search(r"at (-?\d+),(-?\d+) (\d+)x(\d+)", o).groups()); ok(abs(ox + ow // 2 - x) < 200 and abs(oy + oh // 2 - y) < 100 and 0 <= ox and ox + ow <= 1280, f"its menu opens there: {o}")
w(f"move {ox + ow // 2} {oy + oh // 2}"); time.sleep(.2); w(f"click {ox + ow // 2} {oy + oh // 2} 1"); w.wait(lambda: "menu" in log(), 5, "menu entry"); ok(True, "an entry of the menu works")
w.wait(lambda: not red(), 5, "icon gone"); ok(True, "when the program ends the icon goes")
for _ in range(3): w(f"exec java -cp {home} XTray"); time.sleep(.3)
w.wait(lambda: len(red()) > 1200, 20, "three icons"); ok(True, "three of them beside each other"); w(f"shot {OUT}/drei.png")
w.quit(); time.sleep(.5); launch("{ XdgAutostart = NO; }"); time.sleep(2.5); ok(not lief(), "autostart can be switched off")
w.quit(); ok("panicked" not in (home / "log").read_text(), "no crash in the log"); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
