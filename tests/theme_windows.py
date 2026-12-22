"""Every window that wears the theme, in a black, a green and a light one. Usage: python3 tests/theme_windows.py PICTURE_DIR"""
import sys
from PIL import Image, ImageChops
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0; bad = []
def ok(c, what):
    global n
    if c: n += 1
    else: bad.append(what)
    print("ok" if c else "BAD", what, flush=True)
luma = lambda p: (p[0] * 3 + p[1] * 6 + p[2]) // 10
fake = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); (fake / "bin").mkdir()
for p in ("pw-dump", "wpctl", "pw-metadata"): (fake / "bin" / p).write_text(f"#!{sys.executable}\n" + (ROOT / "tests/fake_pw.py").read_text()); (fake / "bin" / p).chmod(0o755)
env = {"PATH": f"{fake}/bin:{os.environ['PATH']}", "FAKE_PW": str(fake), "DBUS_SYSTEM_BUS_ADDRESS": f"unix:path={fake}/none"}
Image.new("RGB", (300, 200), (200, 120, 40)).save(fake / "bild.png")
(fake / "liste").write_text("Monitor: DP-1 Iiyama PL2783Q\nMonitor: DP-2 Dell\nWindow: Neues Fenster - Firefox (Xy12)\n")
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def judge(i, name):
    i.save(OUT / f"{name}.png")
    if name.endswith("wmshot"): i = i.crop((0, i.height - 44, i.width, i.height))  # below the dark mat of the picture
    cols = i.getcolors(1 << 20); back = max(cols)[1]; b = luma(back); seen = [luma(p) for c, p in cols if c > 40]
    ok(b >= 45 and min(seen) <= b - 25 and max(seen) >= b + 10, f"{name}: plate {back}, darkest {min(seen)}, lightest {max(seen)}")
def settled(f):
    "the picture once it no longer changes"
    a = f(); end = time.time() + 6
    while time.time() < end:
        time.sleep(.3); b = f()
        if a.tobytes() == b.tobytes(): return b
        a = b
    return a
for t in ("Styles/Interlace", "Themes/Matrix", "Themes/Pastel"):
    name = t.split("/")[1]; home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); conf = home / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True)
    conf.write_text('{ WindowPlacement = center; SaverAfter = 0; RunKey = "Mod1+F2"; ExitKey = "Mod1+F3"; }')
    w = WM(profile="release", size="1000x700", home=home, extra=env); w(f"theme {ROOT / 'assets' / (t + '.style')}"); w.wait(lambda: "MenuTextBack" in conf.read_text(), what="theme"); w("move 900 690")
    empty = settled(lambda: shot("leer"))
    def grown(what): return w.wait(lambda: (lambda b: b and b[2] - b[0] > 150 and b)(ImageChops.difference(shot("leer2"), empty).getbbox()), what=what)
    for app, cmd in (("wmsound", "wmsound -w"), ("wmwireless", "wmwireless -w"), ("wmshare", f"wmshare < {fake}/liste"), ("wmshot", f"wmshot {fake}/bild.png")):
        w(f"exec {w.bin}/{cmd}"); q = w.wait(lambda: next((v for v in w.wins().values() if v["app"].lower() == app), None), what=app)
        box = (q["x"], q["y"], q["x"] + q["w"], q["y"] + q["h"]); grown(app); judge(settled(lambda: shot("jetzt").crop(box)), f"{name}-{app}")
        w(f"close {q['id']}"); w.wait(lambda: not w.wins(), what=app + " closed"); w("move 900 690"); w.wait(lambda: not ImageChops.difference(shot("leer2").crop((200, 100, 800, 600)), empty.crop((200, 100, 800, 600))).getbbox(), what="empty")
    for what, key in (("ausfuehren", "Mod1+F2"), ("abmelden", "Mod1+F3")):
        w(f"key {key}"); b = grown(what); settled(lambda: shot("jetzt")); judge(shot("jetzt").crop(b), f"{name}-{what}"); w("key Escape"); time.sleep(.3)
    w("exec notify-send -t 0 -A ok=Antworten -A no=Schließen 'Neue Nachricht' 'So sieht eine Meldung aus.'"); b = grown("message"); judge(settled(lambda: shot("jetzt").crop(b)), f"{name}-meldung")
    w("lock"); w.wait(lambda: any(l.startswith("lock true surfaces 1") for l in w("dump")), what="lock"); time.sleep(.8); i = shot("jetzt"); judge(i.crop((330, 250, 670, 450)), f"{name}-sperre"); i.save(OUT / f"{name}-sperre-ganz.png")
    w.quit()
assert not bad, bad
print(n, "passed")
