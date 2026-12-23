"""The keys for Lucyna Shot. With its path the real program is started, too. Usage: python3 tests/lucyna_shot.py PICTURE_DIR [.../bin/lucyna-shot]"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); b = home / ".local/bin"; b.mkdir(parents=True)
clean = ":".join(p for p in os.environ["PATH"].split(":") if not pathlib.Path(p, "lucyna-shot").exists())
w = WM(profile="release", home=home, extra={"PATH": clean, "LIBVA_DRIVER_NAME": "keiner", "QT_QPA_PLATFORM": "wayland"}); time.sleep(.6)
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
a = shot("vorher").tobytes(); w("key Mod4+Print"); time.sleep(.4); ok(shot("fehlt").tobytes() != a, "a note says that it is missing"); time.sleep(2)
f = b / "lucyna-shot"; f.write_text(f'#!/bin/sh\necho "$*" >> {home}/ran\n'); f.chmod(0o755); ran = home / "ran"
w("key Mod4+Print"); w.wait(ran.exists, what="started"); w("key Mod4+Shift+r"); w.wait(lambda: len(ran.read_text().split("\n")) > 2, what="film"); ok(ran.read_text() == "-r\n-R region\n", "both keys start it out of ~/.local/bin")
w("key Mod4+Shift+s"); time.sleep(.5); ok(ran.read_text() == "-r\n-R region\n", "wmshot keeps its keys"); w("key Escape"); time.sleep(.3)
if len(sys.argv) > 2:
    f.write_text(f'#!/bin/sh\nexec {sys.argv[2]} "$@" 2>>{home}/lucyna.log\n'); a = shot("davor"); w("key Mod4+Print")
    def dim(): return sum(shot("auswahl").convert("L").tobytes()) < .85 * sum(a.convert("L").tobytes())
    w.wait(dim, 15, "selection of Lucyna Shot"); time.sleep(1); shot("auswahl"); ok(True, "the real one darkens the screen for the choice")
    w("move 300 200"); w("down"); w("move 500 350"); w("move 700 500"); w("up"); time.sleep(.8); shot("gewaehlt"); w("key Return"); time.sleep(3); shot("danach"); print(*(l for l in w("dump") if "lucyna" in l), sep="\n"); log = (home / "lucyna.log").read_text(); ok("Segmentation" not in log and "ASSERT" not in log, "it does not crash"); print(log[-600:])
w.quit(); print(n, "passed")
