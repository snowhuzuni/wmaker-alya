"""The window for screenshots: marks, undo, copy, save, crop, new pictures. Usage: python3 tests/wmshot.py PICTURE_DIR"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True); C = D / "WindowMaker"
C.write_text('{ WindowPlacement = auto; }'); pics = home / "Pictures/Bildschirmfotos"
w = WM(profile="release", home=home)
def line(s): return next(l for l in w("dump") if l.startswith(s))
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def app(): return next((x for x in w.wins().values() if x["app"] == "wmshot"), None)
def gone(): w.wait(lambda: not app(), 8, "window closes"); time.sleep(.2)
def opened(): w.wait(app, 12, "window opens"); time.sleep(.7); return app()
def files(): return sorted(pics.glob("screenshot_*.png"))
def pic(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def drag(a, b, *via):
    w(f"move {a[0]} {a[1]}"); w("down")
    for p in (*via, b): w(f"move {p[0]} {p[1]}"); time.sleep(.04)
    w("up"); time.sleep(.25)
def take(a=(200, 150), b=(700, 500)): w("key Mod4+Shift+s"); drag(a, b, (300, 300)); return opened()
def at(x, y): q = app(); w(f"click {q['x'] + x} {q['y'] + y}"); time.sleep(.25)
def tool(i): at(14 + i * 34 + 16, 25)
def color(i): at(366 + i * 24 + 12, 25)
def size(i): at(568 + i * 28 + 13, 25)
def bottom(x): q = app(); at(x if x > 0 else q["w"] + x, q["h"] - 23)
def canvas(x, y):
    "a point of the picture 501 x 351, which is shown in its own size"
    q = app(); return q["x"] + 14 + (q["w"] - 28 - 501) // 2 + x, q["y"] + 50 + y
def typ(t):
    for c in t: w("key " + {" ": "space", "/": "slash", ".": "period", "-": "minus", "_": "underscore", "~": "asciitilde"}.get(c, c))
def saved(): return Image.open(files()[0]).convert("RGB")
def modal(x): q = app(); w(f"click {q['x'] + (q['w'] - 440) // 2 + x} {q['y'] + (q['h'] - 120) // 2 + 97}"); time.sleep(.4)
def panel(x, y): q = app(); w(f"click {q['x'] + (q['w'] - 580) // 2 + x} {q['y'] + (q['h'] - 442) // 2 + y}"); time.sleep(.45)
def wipe(): [w("key BackSpace") for _ in range(60)]
def row(i): panel(260, 79 + i * 18 + 9)
RED, GREEN = (224, 27, 36), (46, 194, 126)

w(f"exec alacritty --class eins"); w.wait(lambda: w.wins(), 15, "term"); time.sleep(.6)
q = take(); ok(len(files()) == 1 and "clips 1" in line("shot "), "the picture is saved, copied and shown"); pic("offen")
ok((q["w"], q["h"]) == (740, 467) and saved().size == (501, 351), "the window fits around it")
orig = saved(); w("key Control+s"); time.sleep(.3); ok(saved().tobytes() == orig.tobytes(), "without marks nothing is written")
drag(canvas(20, 300), canvas(120, 300), canvas(60, 320)); tool(3); color(3); drag(canvas(20, 200), canvas(120, 200)); ok(saved().tobytes() == orig.tobytes(), "marks are not in the file yet")
w("key Control+s"); time.sleep(.5); s = saved(); ok(s.getpixel((20, 300)) == RED and s.getpixel((60, 200)) == GREEN and s.getpixel((114, 200)) == GREEN, "pen and arrow, where they were drawn")
tool(4); size(2); drag(canvas(150, 50), canvas(250, 120)); tool(5); drag(canvas(300, 50), canvas(400, 120)); tool(1); color(2); drag(canvas(150, 200), canvas(300, 200)); tool(2); color(4); size(0); drag(canvas(150, 250), canvas(300, 280))
tool(7); color(0); size(1); at(0 + canvas(350, 200)[0] - app()["x"], 250); at(canvas(400, 200)[0] - app()["x"], 250)
tool(6); color(5); x, y = canvas(30, 30); w(f"click {x} {y}"); typ("Hallo Welt"); time.sleep(.3); pic("tippen"); w("key Return"); time.sleep(.3); pic("alles")
w("key Control+s"); time.sleep(.5); s = saved(); box = s.crop((30, 30, 120, 60)); ok(any(box.getpixel((i, j))[2] > 120 > box.getpixel((i, j))[1] for i in range(90) for j in range(30)), "typed text is in the picture")
ok(s.getpixel((200, 50)) == GREEN and s.getpixel((350, 50)) == GREEN and s.getpixel((200, 85)) == orig.getpixel((200, 85)), "rectangle and ellipse are hollow")
full = s.tobytes()
tool(8); drag(canvas(20, 20), canvas(140, 70)); w("key Control+s"); time.sleep(.5); m = saved(); ok(m.getpixel((24, 24)) == m.getpixel((30, 30)) and m.tobytes() != full, "pixelated in blocks")
w("key Control+z"); time.sleep(.3); w("key Control+s"); time.sleep(.5); ok(saved().tobytes() == full, "undone, what was below is back")
w("key Control+Shift+z"); time.sleep(.3); w("key Control+s"); time.sleep(.5); ok(saved().tobytes() == m.tobytes(), "and done again")
tool(9); x, y = canvas(100, 100); w(f"move {x} {y}"); w("down"); w(f"move {x + 60} {y + 40}"); w(f"move {x + 200} {y + 150}"); time.sleep(.2); pic("zuschneiden"); w("up"); time.sleep(.3); pic("zugeschnitten")
w("key Control+s"); time.sleep(.5); ok(saved().size == (200, 150), "cropped"); w("key Control+z"); time.sleep(.3)
bottom(-176); w.wait(lambda: "clips 2" in line("shot "), 5, "copied"); ok(True, "copied with its marks")
w("key Escape"); time.sleep(.4); pic("frage"); ok(app(), "asks before marks get lost"); modal(60); gone(); ok(saved().size == (200, 150), "discarded, the file stays")

q = take(); ok(len(files()) == 2, "a second picture"); bottom(-304); pic("name"); wipe(); typ("kopie"); panel(390, 419); ok((pics / "kopie.png").exists() and len(files()) == 2, "saved under another name")
bottom(-304); wipe(); typ("kopie"); w("key Return"); time.sleep(.3); ok("osd" in line("shot ") and app(), "its own name may be taken again"); w("key Escape"); gone()
q = take(); a = files(); bottom(170); modal(260); gone(); ok(len(files()) == len(a) - 1 and list(home.rglob("Trash/files/*.png")) + list(pathlib.Path("/tmp").glob(".Trash-*/files/screenshot_*.png")), "deleted into the trash")

# The folder is chosen in lists
for d in ("Alben/Sommer", "Alben/Winter", "Belege", ".versteckt"): (home / d).mkdir(parents=True)
own = {"DESKTOP": "Schreibtisch", "DOCUMENTS": "Dokumente", "DOWNLOAD": "Downloads", "MUSIC": "Musik", "PICTURES": "Pictures", "VIDEOS": "Videos"}
for d in own.values(): (home / d).mkdir(exist_ok=True)
(home / ".config").mkdir(exist_ok=True); (home / ".config/user-dirs.dirs").write_text("".join(f'XDG_{k}_DIR="$HOME/{v}"\n' for k, v in own.items()))
q = take(); bottom(-304); pic("orte"); panel(60, 79 + 9); time.sleep(.1); wipe(); typ("kopfzeile"); w("key Return"); time.sleep(.4); ok((pics / "kopfzeile.png").exists(), "a click on a heading changes nothing"); w("key Escape"); gone()
q = take(); bottom(-304); panel(60, 79 + 3 * 18 + 9); wipe(); typ("akte"); w("key Return"); time.sleep(.4); ok((home / "Dokumente/akte.png").exists(), "the places are in the usual order"); w("key Escape"); gone()
q = take(); bottom(-304); [w("key Left") for _ in range(8)]; time.sleep(.3); names = sorted((d for d in os.listdir("/") if not d.startswith(".") and os.path.isdir("/" + d)), key=str.lower)
if "mnt" in names:
    d = names.index("mnt") - names.index("tmp")  # the folder it came from is marked
    [w("key Down" if d > 0 else "key Up") for _ in range(abs(d))]; w("key Right"); time.sleep(.4); pic("mnt")
w("key Escape"); w("key Escape"); gone()
q = take(); src = files()[-1]; bottom(-304); panel(60, 79 + 27); pic("ordner"); row(0); pic("alben"); row(1); wipe(); typ("schnee"); pic("winter"); panel(390, 419)
ok((home / "Alben/Winter/schnee.png").exists() and src.exists(), "saved into a folder that was clicked"); ok("Folder" not in (D / "WMShot").read_text(), "new pictures still go to the usual one"); w("key Escape"); gone()
q = take(); bottom(-304); panel(60, 79 + 27); x, y = q["x"] + (q["w"] - 580) // 2 + 260, q["y"] + (q["h"] - 442) // 2 + 88; w(f"click {x} {y}"); w(f"click {x} {y}"); time.sleep(.5); wipe(); typ("doppelt"); w("key Return"); time.sleep(.4)
ok((home / "Alben/doppelt.png").exists(), "a double click enters only one folder"); w("key Escape"); gone()
q = take(); src = files()[-1]; bottom(-304); panel(60, 79 + 27); panel(70, 419); typ("neu"); pic("neuer-ordner"); w("key Return"); time.sleep(.4); ok((home / "neu").is_dir(), "a new folder"); panel(60, 349); pic("immer"); w("key Return"); time.sleep(.5)
ok((home / "neu" / src.name).exists() and str(home / "neu") in (D / "WMShot").read_text(), "its name is kept where it is free, and the folder is remembered"); color(2); w("key Escape"); gone()
k = len(files()); m = len(list((home / "neu").glob("*.png"))); q = take(); ok(len(files()) == k and len(list((home / "neu").glob("*.png"))) == m + 1, "new pictures go there, also after another choice was stored")
bottom(-304); w("key Left"); w("key Down"); w("key Down"); w("key Right"); time.sleep(.3); pic("tasten"); wipe(); typ("beleg"); w("key Return"); time.sleep(.4); ok((home / "Belege/beleg.png").exists() or (home / "Alben/beleg.png").exists() or list(home.glob("*/beleg.png")), "with the arrow keys"); w("key Escape"); gone()
(home / "neu").rename(home / "weg"); k = len(files()); take(); ok(len(files()) == k + 1 and not (home / "neu").exists(), "while the folder is missing, the usual one is taken"); w("key Escape"); gone(); (home / "weg").rename(home / "neu")
take(); bottom(-304); panel(60, 349); pic("nicht-mehr"); w("key Return"); time.sleep(.5); ok("Folder" not in (D / "WMShot").read_text(), "switched off, the usual folder counts again"); w("key Escape"); gone()
take(); bottom(-304); [w("key Left") for _ in range(8)]; time.sleep(.3); pic("wurzel"); wipe(); typ("geht-nicht"); w("key Return"); time.sleep(.4); pic("verweigert")
ok(app() and not list(home.rglob("geht-nicht.png")) and not pathlib.Path("/geht-nicht.png").exists(), "where nothing may be written it is not saved"); w("key Escape"); time.sleep(.3); ok(app(), "and the window for saving was still open"); w("key Escape"); gone()
q = take((300, 300), (340, 330)); bottom(-304); pic("klein"); ok(app()["h"] >= 442, "there is room for it with a small picture too"); w("key Escape"); time.sleep(.3); w("key Escape"); gone()
q = take(); k = len(files()); bottom(60); time.sleep(.7); q = app(); ok((q["w"], q["h"]) == (430, 262), "a new picture: what and when"); pic("neu")
at(60, 34 + 25 + 11); at(320, 34 + 25 + 11); at(60, 161); pic("gewaehlt"); w("key Return"); gone(); time.sleep(.6); ok("osd Some(\"3\")" in line("shot ") or "osd Some(\"2\")" in line("shot "), "it counts down"); pic("zaehlt")
opened(); ok(len(files()) == k + 1 and Image.open(files()[-1]).size == (1280, 800), "the whole monitor, after three seconds"); pic("gross")
q = app(); ok(q["w"] <= 1024 and q["h"] <= 640, "a large picture is shown smaller"); w("key Escape"); gone()
t = (D / "WMShot").read_text(); ok("Mode = 1" in t and "Delay = 1" in t and "Pointer = 1" in t, "the choice is remembered")
eins = next(i for i, v in w.wins().items() if v["app"] == "eins"); w(f"exec {w.bin}/wmshot"); opened(); at(60, 34 + 75 + 11); at(320, 34 + 11); at(350, 239); gone(); opened(); v = w.wins()[eins]; z = Image.open(files()[-1]).size
ok(v["w"] <= z[0] <= v["w"] + 2 and z[1] > v["h"], f"the focused window, not our own {z}"); w("key Escape"); gone()
w(f"exec {w.bin}/wmshot"); opened(); at(60, 34 + 11); w("key Return"); gone(); w.wait(lambda: line("shot ").startswith("shot true"), 5, "pick"); ok(True, "picking starts from there"); w("key Escape")
f = home / "fremd.png"; Image.new("RGB", (300, 200), (255, 255, 255)).save(f); b = f.read_bytes(); w(f"exec {w.bin}/wmshot {f}"); opened(); x, y = app()["x"] + 370, app()["y"] + 130; drag((x, y), (x + 40, y)); w("key Control+s"); time.sleep(.5)
ok(f.read_bytes() == b and (home / "fremd_markiert.png").exists(), "a picture from elsewhere is not changed, the marks go into a copy"); w("key Escape"); gone()
def theme(name):
    w(f"theme {w_root / 'assets/Themes' / (name + '.style')}"); time.sleep(2.6)
w_root = pathlib.Path(__file__).resolve().parent.parent
q = take(); drag(canvas(50, 250), canvas(200, 250)); px = lambda i: i.getpixel((app()["x"] + 5, app()["y"] + 230))
ok(px(pic("grau")) == (170, 170, 170), "grey without a theme"); theme("Matrix"); ok(px(pic("matrix")) == (44, 57, 48), "the open window follows the theme at once")
bottom(-304); pic("matrix-name"); w("key Escape"); time.sleep(.3)
for t in ("Weihnachten", "Blau", "Pastel", "OpenStep"): theme(t); pic(t.lower())
w("key Escape"); time.sleep(.4); modal(60); gone(); theme("Weihnachten"); w(f"exec {w.bin}/wmshot"); opened(); ok(px(pic("weihnachten-neu")) == (27, 74, 48), "and starts with it"); w("key Escape"); gone()
C.write_text('{ WindowPlacement = auto; ScreenshotWindow = No; }'); time.sleep(1.5); k = len(files()); w("key Print"); drag((300, 200), (500, 400)); w.wait(lambda: len(files()) == k + 1, 5, "file"); time.sleep(1); ok(not app(), "switched off, no window appears")
w(f"exec {w.bin}/wprefs --page expert"); w.wait(lambda: any(v["app"] == "WPrefs" for v in w.wins().values()), what="wprefs"); time.sleep(.9); pic("wprefs")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
