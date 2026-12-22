"""Preferences, screen lock, dockapps and the tray menu. Usage: python3 tests/extras.py [picture directory]
Never presses Enter in the locker: wrong passwords count against the real account."""
import ast, sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(tempfile.mkdtemp()); OUT.mkdir(exist_ok=True)
w = WM(profile="release", size="1280x800"); conf = w.tmp / "GNUstep/Defaults/WindowMaker"; n = 0
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump"))
    n += 1; print("ok", what, flush=True)
def menus(): return [(m[1], int(m[2]), int(m[3]), int(m[4]), int(m[5]), ast.literal_eval(m[6])) for l in w("dump") if (m := re.match(r'menu "(.*)" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l))]
def pick(text, b=1):
    t, x, y, o, h, r = next(m for m in reversed(menus()) if any(text in i for i in m[5]))
    i = next(i for i, s in enumerate(r) if text in s); w(f"click {x + 20} {y + o + i * h + h // 2} {b}"); time.sleep(.15)
def app(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def over(): return [tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))]
def text(): return conf.read_text() if conf.exists() else ""
def tile(a):
    "top left corner of a dockapp's tile in the dock"
    return 1280 - 64, 64 * next(int(m[1]) for l in w("dump") if (m := re.match(r"dock (\d+) (\S+)", l)) and m[2] == a)
def state(): return next(l for l in w("dump") if l.startswith("lock "))

# a program that already runs on the desktop outside hands over to that and opens nothing here
(w.tmp / "GNUstep/Defaults").mkdir(parents=True, exist_ok=True)
fake = w.tmp / "fakebrowser"; fake.write_text("#!/bin/sh\nexit 0\n"); fake.chmod(0o755)
root = w.tmp / "GNUstep/Defaults/WMRootMenu"; root.write_text(f'(Test, ("Los", EXEC, "{fake}"))')
w("click 600 400 3"); pick("Los"); time.sleep(2.5); ok("panel false" in w("dump")[0], "a program that just ends gives no message")
other = subprocess.Popen(["fakebrowser", "60"], executable="/usr/bin/sleep", env={"WAYLAND_DISPLAY": "wayland-99"})
w("click 600 400 3"); pick("Los"); time.sleep(2.5); w(f"shot {OUT}/woanders.png"); ok("panel true" in w("dump")[0], "a program running outside is explained")
w("key Return"); other.kill(); root.unlink(); time.sleep(.3); ok("panel false" in w("dump")[0], "the message goes away")

# dockapps: on and off from the menu, and by the dock menu
time.sleep(1)
for how in ("menu", "dock"):
    w("click 600 400 3"); pick("Dockapps"); pick("Zeit"); ok(any("wmclock" in i for m in menus() for i in m[5]), "dockapps menu is shown")
    pick("wmclock"); a = w.wait(lambda: app("dockapp.wmclock"), what="wmclock"); time.sleep(.5)
    ok(any("dockapp.wmclock" in l for l in w("dump") if l.startswith("dock ")) or a, "dockapp starts from the menu")
    if how == "menu":
        pick("wmclock"); w("click 60 700")
    else:
        w("click 60 700"); tx, ty = tile("dockapp.wmclock"); w(f"click {tx + 30} {ty + 30} 3"); time.sleep(.2); w(f"shot {OUT}/dockmenu.png"); pick("Beenden und entfernen")
    w.wait(lambda: not app("dockapp.wmclock"), what="wmclock gone")
    ok(not any("wmclock" in l for l in w("dump") if l.startswith("dock ")), f"dockapp goes away again ({how})")

# tray menu
log = w.tmp / "tray"; w(f"exec {w.bin}/wmsystemtray"); a = w.wait(lambda: app("dockapp.wmsystemtray"), what="tray"); time.sleep(1)
w(f"exec python3 {ROOT}/tests/tray.py {log}"); time.sleep(2); tx, ty = tile("dockapp.wmsystemtray"); w(f"shot {OUT}/tray.png")
hit = None
for dy in (14, 32, 50):
    for dx in (14, 32, 50):
        if not over(): w(f"click {tx + dx} {ty + dy} 3"); time.sleep(.5)
ok(over(), "right click on a tray icon opens its menu"); w(f"shot {OUT}/traymenu.png")
x, y, ww, h = over()[0]; 
w(f"move {x + 20} {y + h - 8}"); w(f"click {x + 20} {y + h - 8}"); time.sleep(.5)
ok("clicked 7" in log.read_text(), "the chosen entry reaches the program"); ok(not over(), "the menu closes")

# preferences
def prefs(page):
    w(f"exec {w.bin}/wprefs --page {page}"); x = w.wait(lambda: app("WPrefs"), what="wprefs"); time.sleep(.5); return w.wins()[x["id"]]
def at(x, y, c="click"): q = app("WPrefs"); w(f"{c} {q['x'] + x} {q['y'] + y}"); time.sleep(.15)
SAVE, CLOSE, REVERT = (790 - 202, 497), (790 - 74, 497), (790 - 330, 497); DLG = (595 - 70, 333)
prefs("focus"); at(40, 264); at(*SAVE); time.sleep(.2); ok(re.search(r"IgnoreFocusClick = YES", text()) is None, "check box off its row does nothing")
at(40, 90 + 192 + 12); at(*REVERT); at(40, 90 + 192 + 12); at(*SAVE); time.sleep(.2); ok("IgnoreFocusClick = YES" in text(), "a check box is saved"); ok("FocusMode" not in text(), "only changed settings are written")
at(*CLOSE); w.wait(lambda: not app("WPrefs"), what="closes"); ok(True, "closes without a question when saved")
prefs("shortcuts"); at(200, 90 + 1 + 3 * 18 + 8); at(150, 520 - 61); w("key Mod4+F12"); time.sleep(.2); w(f"shot {OUT}/keys.png"); at(*SAVE); time.sleep(.2); ok(not menus(), "recording keeps the shortcut from the window manager"); ok('RunKey = "Mod4+F12"' in text(), "a recorded shortcut is saved")
at(150, 520 - 61); w("key Mod1+Shift+F12"); time.sleep(.2); at(*SAVE); time.sleep(1.3); ok('RunKey = "Mod1+Shift+F12"' in text() and "RootMenuKey = None" in text(), "a shortcut moves from its old action")
at(*CLOSE); w.wait(lambda: not app("WPrefs")); w("key Mod1+Shift+F12"); time.sleep(.3); ok("panel true" in w("dump")[0], "the new shortcut works at once"); w("key Escape"); time.sleep(.2)
prefs("lock"); at(280, 90 + 38); time.sleep(.5); ok(over(), "a choice opens"); w(f"shot {OUT}/choice.png"); x, y, ww, h = over()[0]; w(f"move {x + 30} {y + 30}"); w(f"click {x + 30} {y + h - 8}"); time.sleep(.3); at(*CLOSE); w(f"shot {OUT}/unsaved.png")
ok(app("WPrefs"), "asks before losing changes"); at(*DLG); w.wait(lambda: not app("WPrefs"), what="saved and closed"); ok("LockAfter = 60" in text(), "a choice is saved")
prefs("appearance"); at(380, 90 + 164 + 47); w(f"shot {OUT}/farbe.png"); at(145 + 80 + 150, 150 + 58, "click"); at(*DLG); time.sleep(.2); at(*SAVE); time.sleep(1.5); w(f"shot {OUT}/farbe2.png"); ok(re.search(r"FTitleBack = \(solid, \"rgb:", text()), "a colour is saved"); at(*CLOSE); w.wait(lambda: not app("WPrefs"))

# monitors
def scale(): return next(l for l in w("dump") if l.startswith("screen "))
w("plug 1000x800"); prefs("screens"); w(f"shot {OUT}/zwei.png")
def setscale(i): at(240, 300 + 84 + 12); time.sleep(.5); x, y, ww, h = over()[0]; r = (h - 2 - 24) / 8; w(f"move {x + 30} {y + 40}"); w(f"click {x + 30} {int(y + 25 + r * i + r / 2)}"); time.sleep(.3); at(*SAVE)
setscale(3); time.sleep(1.4); ok("@1.5" in scale(), "a new scale is tried at once"); w(f"shot {OUT}/behalten.png"); ok("Scale" in text(), "and stands in the file")
time.sleep(14.5); ok("@1 " in scale() and "Screens" not in text(), "without an answer the old setting returns")
setscale(3); time.sleep(1.4); at(*DLG); time.sleep(16); ok("@1.5" in scale(), "a confirmed setting stays")
w(f"shot {OUT}/gross.png"); at(*CLOSE); w.wait(lambda: not app("WPrefs"))

# lock
w("exec alacritty"); w.wait(lambda: app("Alacritty")); time.sleep(.5); w("lock"); w.wait(lambda: state().startswith("lock true surfaces 2"), what="locked"); time.sleep(.7); w(f"shot {OUT}/sperre.png")
w("click 600 400 3"); ok(not menus(), "no menu while locked"); w("key Mod1+Shift+F12"); w("key Mod1+Shift+F11"); ok(not menus(), "no shortcuts while locked")
w("plug 900x700"); w.wait(lambda: "surfaces 3" in state(), what="third"); ok(True, "a new monitor is covered as well"); time.sleep(.5); w(f"shot {OUT}/sperre3.png")
def lockers(): return [int(p.name) for p in pathlib.Path("/proc").glob("[0-9]*") if (p / "cmdline").exists() and (p / "cmdline").read_bytes().startswith(str(w.bin / "wmlock").encode()) and str(w.tmp).encode() in (p / "environ").read_bytes()]
old = lockers(); ok(len(old) == 1, "one locker runs"); os.kill(old[0], 9); st = [state() for _ in range(40) if not time.sleep(.02)]; ok(all(l.startswith("lock true") for l in st), "a crashed locker leaves the screen locked")
w.wait(lambda: "surfaces 3" in state(), what="new locker"); ok(lockers() != old, "a new locker appears")
w.quit(); print(n, "passed")
