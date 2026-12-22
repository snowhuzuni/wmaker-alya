"""Dragging the panels (wallpaper chooser, info, ...) by their title bar. Usage: python3 tests/panel_move.py PICTURE_DIR"""
import sys
from PIL import Image, ImageChops
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
def ok(c, what):
    global n; assert c, what; n += 1; print("ok ", what)
def shot(w, name="px"): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def menu(w, *keys): w("key Mod1+Shift+F12"); [w(f"key {k}") for k in keys]; time.sleep(1.5)
chooser = ["Down"] * 6 + ["Right", "Return"]
def drag(w, a, b): w(f"move {a[0]} {a[1]}"); w("down"); w(f"move {(a[0] + b[0]) // 2} {(a[1] + b[1]) // 2}"); w(f"move {b[0]} {b[1]}"); w("up"); time.sleep(.3)
def box(w, empty, name="px"): return ImageChops.difference(shot(w, name), empty).getbbox()

w = WM(profile="release", size="1600x1000"); w("move 5 990"); time.sleep(.5); empty = shot(w)
menu(w, *chooser); a = box(w, empty, "mitte"); size = (a[2] - a[0], a[3] - a[1])
ok(abs(a[0] + a[2] - 1600) < 4 and abs(a[1] + a[3] - 1000) < 4, "opens in the middle")
drag(w, (a[0] + 200, a[1] + 8), (a[0] + 50, a[1] - 92)); b = box(w, empty, "gezogen")
ok(b == (a[0] - 150, a[1] - 100, a[2] - 150, a[3] - 100), "title bar moves it")
drag(w, (b[0] + 4, b[1] + 200), (b[0] + 300, b[1] + 300)); ok(box(w, empty) == b, "only the title bar does")
before = shot(w); w(f"click {b[0] + 10 + 260} {b[1] + 45}"); time.sleep(.5); ok(shot(w) != before and box(w, empty) == b, "buttons work at the new place")
drag(w, (b[0] + 200, b[1] + 8), (b[0] + 200, 999)); c = box(w, empty); ok(c[1] < 1000 - 15, "title bar stays within reach at the bottom")
drag(w, (c[0] + 200, c[1] + 8), (0, 0)); c = box(w, empty); ok(c[1] == 0 and c[2] >= 60, "and at the top left")
drag(w, (c[2] - 60, 8), (1000, 300)); c = box(w, empty); w(f"click {c[2] - 10} {c[1] + 10}"); time.sleep(.5); ok(box(w, empty) is None, "close button works at the new place")
menu(w, *chooser); ok(box(w, empty) == a, "next time in the middle again"); w("key Escape"); time.sleep(.5)
w("key Mod4+space"); time.sleep(1); d = box(w, empty); drag(w, (d[0] + 100, d[1] + 6), (d[0] + 200, d[1] + 90)); ok(box(w, empty) in (d, None), "the launcher stays where it is"); w.quit()
w = WM(profile="release", size="1400x900", sizes=("1400x900",)); w("move 5 890"); time.sleep(.5); empty = shot(w); print(empty.size)
menu(w, *chooser); a = box(w, empty); two = empty.size[0] > 1400
if two:
    drag(w, (a[0] + 200, a[1] + 8), (a[0] + 1600, a[1] + 8)); b = box(w, empty, "zweiter"); ok(b == (a[0] + 1400, a[1], a[2] + 1400, a[3]), "over to the other monitor")
    w("key Escape"); time.sleep(.5); ok(box(w, empty) is None, "and closes there")
w.quit(); print(n, "checks passed")
