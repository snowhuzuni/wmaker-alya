"""The Clip, running programs and miniwindows form one bar above or below the windows; Super+Shift+S takes a picture. Usage: python3 tests/clip_minis.py PICTURE_DIR"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
(D / "WindowMaker").write_text('{ MaximizeKey = "Mod4+M"; WindowPlacement = auto; }')
(D / "WMState").write_text('{ Clip = { Position = "0,-64"; }; }')
def launch():
    global w
    w = WM(profile="release", home=home)
def line(s): return next(l for l in w("dump") if l.startswith(s))
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1000:]
    n += 1; print("ok", what, flush=True)
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def term(a): w(f"exec alacritty --class {a}"); w.wait(lambda: win(a), 15, a); time.sleep(.6)
def icons(): return [(k, int(x), int(y)) for k, x, y in re.findall(r"\((\w+)\([^)]*\), (-?\d+), (-?\d+)\)", line("cliptop"))]
def minis(): return [i[1:] for i in icons() if i[0] == "Mini"]
def pic(name, box): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB").crop(box).tobytes()
def dbl(x, y): w(f"click {x} {y} 1"); w(f"click {x} {y} 1"); time.sleep(.6)
def toggle():
    "the third entry from the end"
    x, y = map(int, re.findall(r"-?\d+", line("clipstate").split("at=")[1])); w(f"click {x + 32} {y + 32} 3"); time.sleep(.3); w(f"shot {OUT}/menue.png")
    for _ in range(3): w("key Up")
    w("key Return"); time.sleep(.5)
def mini(): w("key Mod1+m"); time.sleep(.6)
def apps(): return [i[1:] for i in icons() if i[0] == "App"]
launch(); term("eins"); term("drei"); term("zwei")
mini(); ok(apps() == [(64, 736), (128, 736), (192, 736)] and minis() == [(256, 736)], "running programs stay beside the Clip, a miniaturized window follows them")
m = (256, 736, 320, 800); free = pic("frei", m); bar = (0, 736, 256, 800); progs = pic("programme", bar)
w(f"activate {win('eins')['id']}"); w("key Mod4+m"); time.sleep(.6); v = win("eins")
ok(v["x"] <= 1 and v["y"] + v["h"] > 780, "the other window covers that place"); ok(pic("maximiert", m) == free, "and the icon is still seen"); ok(pic("leiste", bar) == progs, "so are the Clip and the running programs")
w(f"activate {win('drei')['id']}"); w("key Mod4+m"); time.sleep(.6); ok(pic("neues", m) == free, "also above another window")
w("key Mod4+f"); time.sleep(.6); ok(pic("vollbild", m) != free, "fullscreen covers it, as it does the Clip"); w("key Mod4+f"); time.sleep(.6); ok(pic("zurueck", m) == free, "and back")
mini(); ok(minis() == [(256, 736), (320, 736)], "the next one follows without a gap")
dbl(352, 768); ok(minis() == [(256, 736)] and "mini=true" in line(f"win {win('drei')['id']} "), "a double click on the second brings it back over the window")
mini(); ok(len(minis()) == 2, "both again")
toggle(); ok("cliptop false" in line("cliptop"), "switched off in the menu of the Clip")
w(f"activate {win('eins')['id']}"); time.sleep(.4); both = (256, 736, 384, 800); off = pic("aus", both)
ok(pic("leiste-hinten", bar) != progs, "now the window covers the whole bar"); dbl(288, 768); ok(len(minis()) == 2, "then the window above gets the clicks")
w("click 32 768 3"); time.sleep(.3); ok(not any(l.startswith("menu") for l in w("dump")), "also where the Clip is"); w("key Escape")
before = line("cliptop"); w("key Mod4+m"); time.sleep(.6); w(f"shot {OUT}/hinten-frei.png"); ok(line("cliptop") == before, "nothing in the bar moves")
w.quit(); ok("OnTop = No" in (D / "WMState").read_text(), "saved"); launch(); ok("cliptop false" in line("cliptop"), "kept after a restart")
toggle(); ok("cliptop true" in line("cliptop"), "and on again")
term("eins"); term("zwei"); mini(); w("key Mod4+m"); time.sleep(.6); ok(minis() == [(192, 736)] and pic("wieder", (192, 736, 256, 800)) == free, "and it lies above once more, behind the two programs")
term("vier"); ok(apps() == [(64, 736), (128, 736), (192, 736)] and minis() == [(256, 736)], "a new program goes in front of it"); w(f"close {win('vier')['id']}"); w.wait(lambda: not win("vier"), 5, "closed"); ok(minis() == [(192, 736)], "and leaves no gap")
# The row belongs to the Clip, whatever corner is set for icons
def drag(a, b): w(f"move {a[0]} {a[1]}"); w("down"); w(f"move {a[0] + 9} {a[1] + 9}"); w(f"move {b[0]} {b[1]}"); time.sleep(.1); w("up"); time.sleep(.6)
def clip(): return tuple(map(int, re.findall(r"-?\d+", line("clipstate").split("at=")[1])))
def move(x, y): c = clip(); drag((c[0] + 32, c[1] + 32), (x + 32, y + 32)); ok(clip() == (x, y), f"the Clip goes to {x},{y}")
(D / "WindowMaker").write_text('{ MaximizeKey = "Mod4+M"; WindowPlacement = auto; IconPosition = trh; }'); time.sleep(1.5)
w(f"activate {win('eins')['id']}"); mini(); ok(minis() == [(64, 736), (128, 736)], "icons belong to the top right corner, miniwindows stay at the Clip")
ok(all(y == 0 and x > 900 for k, x, y in icons() if k != "Mini") and len(icons()) == 4, "the others are in their corner")
move(500, 736); ok(minis() == [(564, 736), (628, 736)], "they come along at the lower edge"); w(f"shot {OUT}/unten.png")
move(1216 - 64, 736); ok(minis() == [(1088, 736), (1024, 736)], "on the right they go to the left")
move(0, 300); ok(minis() == [(0, 364), (0, 428)], "at the side they follow the edge"); w(f"shot {OUT}/seite.png")
move(0, 0); ok(minis() == [(0, 64), (0, 128)], "and down from the upper corner")
w(f"exec {w.bin}/wmclock"); w.wait(lambda: any(l.startswith("dock ") for l in w("dump")), what="dockapp"); time.sleep(.6)
drag((1248, 64 + 14), (64 + 32, 32)); ok(any(l.startswith("clip 1,0") for l in w("dump")) and minis() == [(128, 0), (192, 0)], "beside a row of icons they go on with that row"); w(f"shot {OUT}/reihe.png")
w("click 32 32 1"); w("click 32 32 1"); time.sleep(.6); ok(minis() == [(0, 64), (0, 128)], "with the Clip folded they close up"); w("click 32 32 1"); w("click 32 32 1"); time.sleep(.6)
dbl(160, 32); ok(len(minis()) == 1, "a double click there works too")
before = minis(); toggle(); ok("cliptop false" in line("cliptop") and minis() == before, "behind the windows they keep their places")
pics = home / "Pictures/Bildschirmfotos"; ps = lambda: list(pics.glob("*.png"))
w("key Mod4+Shift+s"); ok(line("shot ").startswith("shot true"), "Super+Shift+S asks what to take")
w("move 200 150"); w("down"); w("move 500 350"); w(f"shot {OUT}/auswahl.png"); w("up"); w.wait(ps, 5, "file"); time.sleep(.3)
ok(Image.open(ps()[0]).size == (301, 201) and "clips 1" in line("shot "), "the area is saved and in the clipboard")
w("key Print"); ok(line("shot ").startswith("shot true"), "Print still does the same"); w("key Escape")
(D / "WindowMaker").write_text('{ PartialCaptureKey2 = None; }'); time.sleep(1.5)
w("key Mod4+Shift+s"); ok(line("shot ").startswith("shot false"), "it can be switched off"); w("key Print"); ok(line("shot ").startswith("shot true"), "without losing Print"); w("key Escape")
# Behind a window the Clip must not unfold just because the pointer passes over that window
w.quit(); (D / "WindowMaker").write_text('{ MaximizeKey = "Mod4+M"; }')
for top in ("No", "Yes"):
    (D / "WMState").write_text('{ Clip = { Position = "0,-64"; AutoCollapse = Yes; OnTop = %s; }; }' % top); launch(); term("eins"); w("key Mod4+m"); time.sleep(.6)
    w("move 32 768"); time.sleep(1.5); ok(("open=true" in line("clipstate")) == (top == "Yes"), f"unfolds under the pointer: in front {top}"); w("move 600 300"); w.quit()
shutil.rmtree(home, ignore_errors=True); print(n, "passed")
