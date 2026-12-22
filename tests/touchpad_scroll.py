"""Two fingers on the touchpad must not race through lists. Usage: python3 tests/touchpad_scroll.py"""
from PIL import Image
from wmtest import *
n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); pics = home / "Bilder/Wallpapers"; pics.mkdir(parents=True)
for i in range(80): Image.new("RGB", (64, 40), (i * 3, 90, 120)).save(pics / f"Bild {i:02}.png")
(home / ".config").mkdir(); (home / ".config/user-dirs.dirs").write_text('XDG_PICTURES_DIR="$HOME/Bilder"\n')
w = WM(profile="release", size="1280x800", home=home)
def ok(c, what):
    global n
    assert c, what; n += 1; print("ok", what, flush=True)
def menu(): return [l for l in w("dump") if l.startswith("menu ")]
def pick(t):
    m = next(m for m in (re.match(r'menu ".*" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l) for l in reversed(menu())) if m and t in m[5]); rows = re.findall(r'"((?:[^"\\]|\\.)*)"', m[5]); w(f"click {int(m[1]) + 40} {int(m[2]) + int(m[3]) + rows.index(t) * int(m[4]) + int(m[4]) // 2}"); time.sleep(.3)
def row(): return next(int(l.split()[-1]) for l in w("dump") if l.startswith("wall row"))
def ws(): return int(w("dump")[0].split()[1])
def fingers(times, px):
    for _ in range(times): w(f"finger {px}")
w("click 600 500 3"); time.sleep(.3); pick("Erscheinungsbild"); pick("Hintergrundbild…"); time.sleep(1.5)
ok(row() == 0, "starts at the top")
fingers(20, 3); ok(row() == 0, "60 pixels are not a row yet")
fingers(25, 3); ok(row() == 1, "135 pixels are one row, not 45")
time.sleep(.5); fingers(100, 5); ok(row() == 5, "500 pixels are four rows more")
fingers(20, -3); ok(row() == 5, "turning round starts afresh"); fingers(30, -3); ok(row() == 4, "and goes back one row")
w("wheel 1"); ok(row() == 5, "a wheel notch is one row"); w("wheel -1"); ok(row() == 4, "also backwards")
for _ in range(4): w("wheel 0.25")
ok(row() == 5, "a fine wheel needs four quarters"); fingers(400, -20); ok(row() == 0, "stops at the top")
w("key Escape"); time.sleep(.4); ok("panel false" in w("dump")[0], "closed")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
