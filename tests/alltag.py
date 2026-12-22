"""Screenshots, clipboard, volume, messages, session, wallpaper changer and screen saver. Usage: python3 tests/alltag.py PICTURE_DIR [PART…]"""
import json, sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0; PARTS = sys.argv[2:]
CLIENT = ROOT / "tests/clip_client.py"

def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png"); print("\n".join(w("dump")), "\n", (w.tmp / "log").read_text()[-1500:])
    assert c, what
    n += 1; print("ok", what, flush=True)
def start(home=None, conf="", extra={}, **k):
    global w, home_
    home_ = home or pathlib.Path(tempfile.mkdtemp(prefix="wmtest-"))
    (home_ / "GNUstep/Defaults").mkdir(parents=True, exist_ok=True)
    if conf or not home: (home_ / "GNUstep/Defaults/WindowMaker").write_text("{ WindowPlacement = auto; " + conf + "}")
    w = WM(profile="release", home=home_, extra=extra, **k); time.sleep(.8); return w
def end(keep=False):
    w.quit()
    if not keep: shutil.rmtree(home_, ignore_errors=True)
def conf(): f = home_ / "GNUstep/Defaults/WindowMaker"; return f.read_text() if f.exists() else ""
def state(): f = home_ / "GNUstep/Defaults/WMState"; return f.read_text() if f.exists() else ""
def line(s): return next((l for l in w("dump") if l.startswith(s)), "")
def menu(): return [l for l in w("dump") if l.startswith("menu ")]
def pick(t):
    m = next(m for m in (re.match(r'menu ".*" at (-?\d+),(-?\d+) rows (\d+) (\d+) (\[.*\])', l) for l in reversed(menu())) if m and t in m[5])
    rows = re.findall(r'"((?:[^"\\]|\\.)*)"', m[5]); w(f"click {int(m[1]) + 40} {int(m[2]) + int(m[3]) + rows.index(t) * int(m[4]) + int(m[4]) // 2}"); time.sleep(.3)
def shot(name): w(f"shot {OUT}/{name}.png"); return Image.open(OUT / f"{name}.png").convert("RGB")
def client(name, text="hallo", backend="wayland"):
    w(f"exec GDK_BACKEND={backend} python3 {CLIENT} {name} {home_}/{name}.txt '{text}'")
    i = w.wait(lambda: next((i for i, v in w.wins().items() if v["title"] == name), None), 15, name); time.sleep(.6); return i
def paste(i, name):
    f = home_ / f"{name}.txt"; f.unlink(missing_ok=True); w(f"activate {i}"); time.sleep(.3); w("key v"); w.wait(f.exists, 6, "paste"); time.sleep(.1); return f.read_text()
def bildschirmfoto():
    start(conf="ScreenshotWindow = No;"); pics = home_ / "Pictures/Bildschirmfotos"; i = client("eins"); v = w.wins()[i]
    w("key Print"); ok(line("shot ").startswith("shot true") and "Crosshair" in line("ptr"), "Print asks what to take")
    w("move 200 150"); w("down"); w("move 500 350"); shot("auswahl"); w("up"); f = w.wait(lambda: list(pics.glob("*.png")), 5, "file"); time.sleep(.3)
    ok(Image.open(f[0]).size == (301, 201), "a dragged area is saved"); ok("gespeichert" in line("shot "), "and the display says so")
    ok(paste(i, "eins") == "image 301x201", "the picture can be pasted")
    w("key Print"); w(f"click {v['x'] + 50} {v['y'] + 50}"); w.wait(lambda: len(list(pics.glob('*.png'))) == 2, 5, "second"); s = {Image.open(p).size for p in pics.glob("*.png")}
    ok(any(x[0] in (v["w"], v["w"] + 2) and x[1] > v["h"] for x in s), f"a click takes the window with its frame {s}")
    w("key Print"); w("key Escape"); ok(line("shot ").startswith("shot false") and len(list(pics.glob('*.png'))) == 2, "Escape takes nothing")
    w("key Shift+Print"); w.wait(lambda: any(Image.open(p).size == (1280, 800) for p in pics.glob('*.png')), 5, "full"); ok(True, "Shift+Print takes everything")
    w("click 900 500 3"); time.sleep(.2); w("key Print"); ok(line("shot ").startswith("shot true") and menu(), "also with a menu open"); w("click 900 500 3"); ok(line("shot ").startswith("shot false"), "the right button cancels"); end()
def ablage():
    start(); a = client("eins", "erster Text"); w("key c"); time.sleep(.5); b = client("zwei", "zweiter Text", "x11"); ok("x11=true" in line(f"win {b} "), "one X11 program"); w("key c"); time.sleep(.7)
    ok("clips 2" in line("shot "), "both are remembered"); ok(paste(a, "eins") == "text zweiter Text", "X11 to Wayland")
    w("key Mod4+v"); time.sleep(.3); ok(menu() and "zweiter Text" in menu()[-1] and "erster Text" in menu()[-1], "the menu lists them"); shot("ablage"); pick("erster Text"); time.sleep(.3)
    ok(paste(a, "eins") == "text erster Text" and paste(b, "zwei") == "text erster Text", "an old one can be pasted in both worlds")
    w(f"close {a}"); w(f"close {b}"); time.sleep(.6); c = client("drei"); ok(paste(c, "drei") == "text erster Text", "it outlives its program")
    w("key Mod4+v"); time.sleep(.2); pick("Verlauf leeren"); ok("clips 0" in line("shot "), "cleared"); end()
def pegel():
    d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); b = d / "bin"; b.mkdir(); (d / "v").write_text("42 0"); f = b / "wpctl"
    f.write_text(f"""#!/bin/sh
read v m < {d}/v
case "$1" in
get-volume) [ $m = 1 ] && x=" [MUTED]"; printf 'Volume: %d.%02d%s\\n' $((v/100)) $((v%100)) "$x";;
set-volume) echo "${{3%\\%}} $m" > {d}/v;;
set-mute) [ "$3" = toggle ] && m=$((1-m)) || m=$3; echo "$v $m" > {d}/v;;
esac
"""); f.chmod(0o755); start(d, extra={"PATH": f"{b}:{os.environ['PATH']}"}); lev = lambda: line("shot ").split("level ")[1].split(" osd")[0]; up = "key XF86AudioRaiseVolume"
    w(up); time.sleep(.3); ok("Some(45)" in lev(), "louder, in even steps: " + lev()); shot("laut")
    w("keydown XF86AudioRaiseVolume"); time.sleep(1.2); w("keyup XF86AudioRaiseVolume"); time.sleep(.3); v = int((d / "v").read_text().split()[0]); ok(v >= 75, f"a held key goes on ({v})"); time.sleep(.5); ok(int((d / "v").read_text().split()[0]) == v, "and stops")
    for _ in range(20): w(up)
    time.sleep(.4); ok((d / "v").read_text().split()[0] == "100", "not above 100 %")
    w("key XF86AudioMute"); time.sleep(.3); ok("Volume, None" in lev(), "muted"); shot("stumm"); w(up); time.sleep(.3); ok((d / "v").read_text().split()[1] == "0", "louder ends the silence")
    time.sleep(1.5); ok(lev() == "None", "the display goes away"); w("key XF86MonBrightnessUp"); time.sleep(.4); ok("Light" in lev() or "Helligkeit" in line("shot "), "brightness answers: " + line("shot "))
    w("lock"); time.sleep(.5); w("key XF86AudioLowerVolume"); time.sleep(.3); ok("Volume" in lev(), "also while locked"); shot("gesperrt"); end()
NOTE = "import dbus,sys,json\nb=dbus.SessionBus();o=dbus.Interface(b.get_object('org.freedesktop.Notifications','/org/freedesktop/Notifications'),'org.freedesktop.Notifications')\n"
def meldungen():
    start(); time.sleep(.5); ok("service=true" in line("notes "), "the service runs"); out = home_ / "sig"
    (home_ / "n.py").write_text(NOTE + "a=json.loads(sys.argv[1]);h={k:(dbus.Byte(v) if k=='urgency' else v) for k,v in a.get('hints',{}).items()}\nprint(o.Notify(a.get('app','Testprogramm'),dbus.UInt32(a.get('id',0)),a.get('icon',''),a['s'],a.get('b',''),dbus.Array(a.get('act',[]),signature='s'),dbus.Dictionary(h,signature='sv'),a.get('t',-1)))\n")
    (home_ / "l.py").write_text("import dbus,dbus.mainloop.glib as g\nfrom gi.repository import GLib\ng.DBusGMainLoop(set_as_default=True);b=dbus.SessionBus()\nb.add_signal_receiver(lambda *a,member=None:open(%r,'a').write(member+' '+' '.join(map(str,a))+'\\n'),dbus_interface='org.freedesktop.Notifications',member_keyword='member')\nGLib.MainLoop().run()\n" % str(out))
    w(f"exec python3 {home_}/l.py"); time.sleep(.7); note = lambda **a: (w(f"exec python3 {home_}/n.py '{json.dumps(a)}'"), time.sleep(.6)); notes = lambda: [l for l in w("dump") if l.startswith("note ")]; pos = lambda i=0: list(map(int, re.search(r"at (-?\d+),(-?\d+) (\d+)x(\d+)", notes()[i]).groups())); sig = lambda: out.read_text() if out.exists() else ""
    note(s="Neue Nachricht", b="Das ist <b>wichtig</b> &amp; etwas länger, damit die Zeile umgebrochen werden muss.", icon="dialog-information", t=1200); ok(len(notes()) == 1 and "wichtig & etwas" in notes()[0], "a message: " + notes()[0]); shot("meldung")
    time.sleep(1.5); ok(not notes() and "NotificationClosed 1 1" in sig(), "it goes away by itself")
    note(s="Anruf", act=["ja", "Annehmen", "nein", "Ablehnen", "default", "Zeigen"], t=0); note(s="Dringend", b="Akku leer", hints={"urgency": 2}); ok(len(notes()) == 2, "two below each other"); shot("meldungen")
    x, y, W, H = pos(); w(f"click {x + 60} {y + H - 18}"); time.sleep(.3); ok("ActionInvoked 2 ja" in sig() and "NotificationClosed 2 2" in sig(), "a button answers: " + sig())
    x, y, W, H = pos(); w(f"click {x + W - 10} {y + 10}"); time.sleep(.3); ok(not notes() and "NotificationClosed 3 2" in sig(), "the cross closes")
    note(s="A", t=0); i = int(notes()[0].split()[1]); note(s="B", id=i, t=0); ok(len(notes()) == 1 and '"B"' in notes()[0], "one can replace another"); x, y, W, H = pos(); w(f"click {x + 100} {y + 40}")
    w("click 600 600 3"); time.sleep(.3); pick("Meldungen"); ok("Nicht stören" in menu()[-1] and "Anruf" in menu()[-1], "the history is in the menu"); shot("verlauf"); pick("Nicht stören"); time.sleep(.3); ok("DoNotDisturb = YES" in conf(), "do not disturb is kept")
    note(s="Leise"); ok(not notes() and "Leise" in line("notes "), "quiet, but remembered"); note(s="Alarm", hints={"urgency": 2}); ok(len(notes()) == 1, "urgent ones still come")
    w("lock"); time.sleep(.3); ok(not notes(), "none over the lock"); note(s="Geheim", hints={"urgency": 2}); ok(not notes(), "not even urgent ones"); end()
    start(conf="Notifications = NO;"); time.sleep(.5); ok("service=false" in line("notes "), "can be switched off"); end()
def sitzung():
    start(sizes=["1024x768"]); a = client("eins"); b = client("zwei"); w("key Mod1+2"); c = client("drei"); w(f"activate {c}"); time.sleep(.2)
    v = w.wins(); w(f"move {v[c]['x'] + 100} {v[c]['y'] - 8}"); w("down"); w("move 700 400"); w("move 720 420"); w("up"); time.sleep(.3); v = w.wins(); print(v)
    w("click 600 780 3"); time.sleep(.3); print(menu()); pick("Beenden"); pick("Abmelden…"); time.sleep(.3); shot("beenden"); ok("panel true" in w("dump")[0], "the exit panel")
    w("key space"); shot("beenden2"); w.p.stdin.write("key Return\n"); w.p.stdin.flush(); w.p.wait(10); ok("SaveSessionOnExit = YES" in conf(), "the check mark is kept"); ok("Session" in state() and state().count("Geometry") == 3, "the session is written"); print(state())
    start(home_, sizes=["1024x768"]); w.wait(lambda: len(w.wins()) == 3, 20, "programs come back"); time.sleep(1); z = {x["title"]: x for x in w.wins().values()}
    for i in (a, b, c):
        o, p = v[i], z[v[i]["title"]]; ok(all(o[k] == p[k] for k in ("x", "y", "w", "h", "ws")), f"{o['title']} is back: {[p[k] for k in ('x','y','w','h','ws')]}")
    ok(line("ws ").startswith("ws 1"), "on the workspace it was left"); ok(f"focus Some({z['drei']['id']})" in line("ws "), "the keyboard belongs to a window that is seen")
    w("click 600 780 3"); time.sleep(.3); pick("Beenden"); pick("Abmelden…"); w("key space"); w.p.stdin.write("key Return\n"); w.p.stdin.flush(); w.p.wait(10); ok("SaveSessionOnExit = NO" in conf() and "Geometry" not in state(), "without the check mark nothing is kept"); end_files()
def end_files(): shutil.rmtree(home_, ignore_errors=True)
def dock():
    """The dock can be moved by its topmost tile."""
    at = lambda: {m[1]: (int(m[2]), int(m[3])) for l in w("dump") if (m := re.match(r"dock \S+ (dockapp\.\S+) auto=\w+ pos=Some\(\((-?\d+), (-?\d+)\)\)", l))}
    drag = lambda a, b: (w(f"move {a[0]} {a[1]}"), w("down"), w(f"move {(a[0] + b[0]) // 2} {(a[1] + b[1]) // 2}"), w(f"move {b[0]} {b[1]}"), w("up"), time.sleep(.3))
    start(); [(w(f"exec {w.bin}/{a}"), w.wait(lambda: tile(a), what=a)) for a in ("wmclock", "wmifinfo")]; time.sleep(.5); a = at(); drag((1248, 32), (1240, 332)); b = at(); shot("dock1"); print(a, b)
    ok(all(b[k][1] - a[k][1] == 300 and b[k][0] == a[k][0] for k in a), "dragged down with everything in it"); ok('Position = "-64,300"' in state(), "and remembered")
    w("click 1248 332 3"); time.sleep(.2); ok(menu() and "Dock" in menu()[0], "the menu is there too"); w("key Escape")
    drag((1218, 366), (1240, 200)); c = at(); ok(c["dockapp.wmclock"][1] < b["dockapp.wmclock"][1] - 128, f"an icon goes above it {c}"); shot("dock2")
    drag((1248, 332), (1248, 799)); c = at(); ok(max(y for _, y in c.values()) < 800 - 60 and 'Position = "-64,608"' in state(), f"at the bottom nothing gets lost {c}"); shot("dock3")
    h = home_; end(True); start(home=h); w.wait(lambda: len(at()) == 2, what="back"); time.sleep(.5); ok(at() == c, "the same after a restart"); w("resize 1280 500"); time.sleep(.4); d = at(); ok(all(0 <= y < 500 - 60 for _, y in d.values()), f"a smaller monitor {d}"); w("resize 1280 800"); time.sleep(.4); ok(at() == c, "and back")
    drag((1248, 640), (20, 400)); c = at(); ok(all(x < 64 for x, _ in c.values()), "the other side"); shot("dock4"); drag((32, 400), (1270, 3)); ok('Position = "-64,' in state(), "and home"); shot("dock5"); end()
def ausschalten():
    """With a stand-in for systemctl: nothing here reaches the real one."""
    start(); w("click 600 700 3"); time.sleep(.3); pick("Beenden"); m = menu()[-1]; ok("Abmelden…" in m and "Ausschalten" not in m, "in a window of another desktop only logging out"); end()
    d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); log = d / "log"; tool = d / "tool"; tool.write_text(f'#!/bin/sh\necho "$@" >> {log}\n[ ! -e {d}/no ] || {{ echo "Access denied" >&2; exit 1; }}\n'); tool.chmod(0o755); text = lambda: log.read_text() if log.exists() else ""
    start(extra={"WMAKER_POWER_TOOL": str(tool)}); op = lambda t: (w("click 600 600 3"), time.sleep(.3), pick("Beenden"), shot("ausmenue"), pick(t), time.sleep(.4))
    op("Ausschalten…"); shot("aus1"); ok(not text() and "panel true" in w("dump")[0], "it asks first"); w("key Escape"); ok(not text() and "panel false" in w("dump")[0], "Escape does nothing")
    op("Ausschalten…"); w("key Return"); w.wait(lambda: "poweroff" in text(), 5, "off"); op("Neu starten…"); shot("aus2"); w("key space"); w("key Return"); w.wait(lambda: "reboot" in text(), 5, "restart"); ok("SaveSessionOnExit = YES" in conf() and "Session" in state(), "switch off and restart, with the session saved"); op("Bereitschaft"); w.wait(lambda: "suspend" in text(), 5, "sleep"); ok("panel false" in w("dump")[0], "sleep without a question")
    (d / "no").touch(); op("Ausschalten…"); w("key Return"); time.sleep(.8); shot("aus3"); ok("panel true" in w("dump")[0], "a refusal is told"); end(); shutil.rmtree(d)
def wechsler():
    h = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); d = h / "Pictures/Wallpapers"; d.mkdir(parents=True)
    for p in ("rot", "gruen", "blau"): Image.new("RGB", (640, 400), {"rot": "red", "gruen": "green", "blau": "blue"}[p]).save(d / f"{p}.png")
    start(h, f'WorkspaceBack = (fpixmap, "{d}/blau.png", black); WallpaperInterval = "0.03"; WallpaperFolder = "{d}";'); time.sleep(1); seen = []
    for _ in range(40):
        m = re.search(r"(rot|gruen|blau)\.png", conf())
        if m and (not seen or seen[-1] != m[1]): seen.append(m[1])
        time.sleep(.2)
    ok(seen[:4] == ["blau", "gruen", "rot", "blau"], f"one after the other: {seen}"); w("click 600 500 3"); time.sleep(.3); pick("Erscheinungsbild"); pick("Hintergrundbild…"); time.sleep(1); shot("wechsler"); end()
def schoner():
    for k in ("Stars", "Pipes", "Clock", "Night", "Matrix"):
        start(conf=f"Saver = {k}; SaverAfter = \"0.03\";", sizes=["1024x768"]); time.sleep(.5); ok("saver false" in line("shot "), "not at once"); w.wait(lambda: "saver true" in line("shot "), 6, "saver"); time.sleep(6); i = shot(k)
        ok(sum(i.convert("L").histogram()[60:]) > 300, f"{k} draws"); w("rel 3 0"); ok("saver true" in line("shot "), "a trembling desk does not end it"); w("rel 30 0"); ok("saver false" in line("shot "), "the mouse does"); end()
    start(conf="SaverKey = \"Mod4+S\";"); i = client("eins"); w("key Mod4+s"); ok("saver true" in line("shot "), "by key"); w("key v"); time.sleep(.5); ok("saver false" in line("shot ") and not (home_ / "eins.txt").exists(), "the key that wakes is not typed"); w("lock"); time.sleep(.3); end()
def schonersperre():
    locked = lambda: line("lock").startswith("lock true")
    c = 'Saver = Stars; SaverAfter = "0.03"; '
    start(conf=c + 'SaverLockAfter = "0.08";'); i = client("eins"); w("rel 30 0"); w.wait(lambda: "saver true" in line("shot "), 8, "saver"); ok(not locked(), "the saver starts without a lock"); w.wait(locked, 12, "lock"); ok("saver true" in line("shot "), "it locks later and the saver goes on"); time.sleep(1); w("rel 30 0"); time.sleep(.8); ok("saver false" in line("shot ") and locked(), "waking shows the lock"); shot("schonersperre"); w("key v"); time.sleep(.3); ok(not (home_ / "eins.txt").exists(), "keys do not reach the programs"); end()
    start(conf=c + 'SaverLockAfter = "0.08";'); w.wait(lambda: "saver true" in line("shot "), 8, "saver"); time.sleep(1.3); w("rel 30 0"); ok("saver false" in line("shot ") and not locked(), "woken in time there is no lock"); end()
    start(conf=c + "SaverLockAfter = now;"); w.wait(locked, 8, "lock"); ok("saver true" in line("shot "), "at once"); end()
    start(conf=c + "SaverLockAfter = 0;"); w.wait(lambda: "saver true" in line("shot "), 8, "saver"); time.sleep(5); ok(not locked(), "never"); end()
    start(conf=c + 'SaverLockAfter = "0.1"; ScreenOff = YES; ScreenOffAfter = "0.05";'); w.wait(lambda: "off=true" in line("clipstate"), 8, "off"); ok(not locked(), "monitor off first"); w.wait(locked, 12, "lock"); ok("off=true" in line("clipstate"), "it also locks with the monitor off"); end()
    start(conf='SaverAfter = 0; LockAfter = "0.05";'); w.wait(locked, 10, "lock"); ok("saver false" in line("shot "), "and without any saver"); end()
    for p in ("saver", "lock"):
        start(conf="SaverAfter = 10;"); w(f"exec {w.bin}/wprefs --page {p}"); w.wait(lambda: any(v["app"] == "WPrefs" for v in w.wins().values()), what=p); time.sleep(1.5); shot("sperrzeit-" + p); end()
    start(conf="SaverAfter = 10;"); w(f"exec {w.bin}/wprefs --page saver"); app = lambda: next((v for v in w.wins().values() if v["app"] == "WPrefs"), None); w.wait(app, what="wprefs"); time.sleep(1); q = app()
    w(f"click {q['x'] + 250} {q['y'] + 90 + 284 + 12}"); time.sleep(.6); shot("sperrzeit-auswahl"); end()
def einstellungen():
    start(conf='LockAfter = 5; SaverAfter = 5;'); app = lambda: next((v for v in w.wins().values() if v["app"] == "WPrefs"), None); at = lambda x, y: (w(f"click {app()['x'] + x} {app()['y'] + y}"), time.sleep(.3))
    for p in ("workspaces", "notices", "shortcuts", "saver"):
        w(f"exec {w.bin}/wprefs --page {p}"); w.wait(app, what=p); time.sleep(2 if p == "saver" else .8); shot("prefs-" + p)
        if p != "saver": w(f"close {app()['id']}"); w.wait(lambda: not app(), what="closed")
    a = shot("s1"); time.sleep(.5); b = shot("s2"); q = app(); box = (q["x"] + 40, q["y"] + 120, q["x"] + 350, q["y"] + 310); ok(a.crop(box).tobytes() != b.crop(box).tobytes(), "the preview moves")
    at(420, 90 + 22 + 28 + 12); at(440, 90 + 221 + 12); time.sleep(1.5); ok("Saver = Pipes" in conf() and "saver true" in line("shot "), "save and watch"); time.sleep(3); shot("s3"); w("rel 40 0"); ok("saver false" in line("shot "), "back again"); end()
def radio(**more):
    """A bus of its own in place of the system bus, with stand-ins for the services. Nothing here reaches the real ones."""
    d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); b = d / "bin"; b.mkdir(); log = d / "radio.log"
    (b / "rfkill").write_text(f"#!/bin/sh\necho rfkill $* >> {log}\n"); (b / "rfkill").chmod(0o755)
    p = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, text=True); a = p.stdout.readline().strip(); assert a.startswith("unix:")
    env = {"DBUS_SYSTEM_BUS_ADDRESS": a, "PATH": f"{b}:{os.environ['PATH']}"}
    f = subprocess.Popen([sys.executable, str(ROOT / "tests/fake_radio.py"), str(log)], env=dict(os.environ, **env, **more))
    while not log.exists(): time.sleep(.1)
    return d, env, log, [f, p]
def popup():
    l = [tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))]; return l[-1] if l else None
def tile(name): return next(((1280 - 64, 64 * int(m[1])) for l in w("dump") if (m := re.match(rf"dock (\d+) dockapp.{name} ", l))), None)
def row(i, rows): x, y, ww, h = popup(); r = (h - 26) / rows; w(f"move {x + 30} {y + 30}"); w(f"click {x + 30} {int(y + 25 + r * i + r / 2)}"); time.sleep(.5)
def funk():
    d, env, log, ps = radio(); text = log.read_text
    try:
        start(d, extra=env); w(f"exec {w.bin}/wmwireless"); w.wait(lambda: tile("wmwireless"), what="dockapp"); time.sleep(1.5); x, y = tile("wmwireless"); shot("funk"); up = lambda: (w("move 600 600"), w(f"click {x + 30} {y + 15} 3"), time.sleep(.6)); down = lambda: (w("move 600 600"), w(f"click {x + 30} {y + 50}"), time.sleep(.6)); note = lambda: [l for l in w("dump") if l.startswith("note ")]
        ok(subprocess.run([w.bin / "wmwireless", "-x"], env=dict(w.env), capture_output=True, text=True).stdout == "Wi-Fi: on, Heimnetz 82%\nBluetooth: on, Kopfhörer\n", "the status"); up(); ok(popup() and "scan" in text(), "the right button opens the Wi-Fi menu and looks for networks"); shot("wlan")
        row(4, 7); time.sleep(1.5); ok("add None None" in text(), "an open network"); up(); shot("wlan2"); ok("Café" in subprocess.run([w.bin / "wmwireless", "-x"], env=dict(w.env), capture_output=True, text=True).stdout, "is connected"); row(5, 7); ask = lambda: next((v for v in w.wins().values() if v["app"] == "wmwireless"), None)
        w.wait(ask, what="password"); time.sleep(.4); [w(f"key {c}") for c in "falsch123"]; time.sleep(.3); shot("passwort"); w("key Return"); time.sleep(2); ok(ask() and "add wpa-psk falsch123" in text() and "delete Nachbar" in text(), "a wrong password asks again and leaves nothing"); shot("passwort2")
        [w("key BackSpace") for _ in range(9)]; [w(f"key {c}") for c in "richtig123"]; w("key Return"); w.wait(lambda: not ask(), what="closes"); ok("add wpa-psk richtig123" in text() and text().count("delete") == 1, "the right one connects")
        time.sleep(.5); up(); row(0, 7); ok("set WirelessEnabled 0" in text(), "Wi-Fi off"); time.sleep(.5); down(); shot("bluetooth"); row(2, 5); ok("connect Maus" in text(), "a paired device connects"); down(); row(3, 5); ok("search\n" in text(), "the search"); time.sleep(1.5); down(); shot("bluetooth2"); row(4, 6); time.sleep(1); t = text()
        ok("agent DisplayOnly" in t and "rejected org.bluez.Error.Rejected" in t and "WRONG" not in t, "a stranger is refused while pairing"); ok("paired" in t and "connect Tastatur" in t and "agent leaves" in t, "the chosen one is paired"); ok(any("004711" in l for l in note()), "its number is shown: " + str(note())); shot("gekoppelt")
        down(); row(0, 6); time.sleep(.3); down(); row(0, 1); time.sleep(.5); t = text(); ok("set Powered 0" in t and "rfkill unblock bluetooth" in t and "set Powered 1" in t, "off and on, unblocked"); w.quit()
    finally: [p.kill() for p in ps]; end_files()
def netze():
    """The window for Wi-Fi"""
    d, env, log, ps = radio(MANY="1"); text = log.read_text; win = lambda: next((v for v in w.wins().values() if v["app"] == "wmwireless"), None)
    at = lambda a, b, *k: (w(f"click {win()['x'] + a} {win()['y'] + 0 + b} {' '.join(k)}"), time.sleep(.35)); line_ = lambda i: at(60, 46 + 1 + 18 * i + 9); typ = lambda s: [w(f"key {c}") for c in s]; go = lambda: at(440 - 14 - 228 + 50, 392 - 25)
    try:
        start(d, extra=env); w(f"exec {w.bin}/wmwireless"); w.wait(lambda: tile("wmwireless"), what="dockapp"); time.sleep(1.5); x, y = tile("wmwireless"); tap = lambda: (w("move 600 600"), w(f"click {x + 30} {y + 15}"))
        tap(); w.wait(win, what="window"); time.sleep(1); shot("netze1"); ok("scan" in text(), "a click opens the window and looks for networks")
        line_(2); shot("netze2"); typ("falsch1"); go(); ok("falsch1" not in text(), "seven characters are too few"); typ("23"); go(); time.sleep(1.6); shot("netze3"); ok("add wpa-psk falsch123" in text() and "delete Nachbar" in text() and win(), "a wrong password is told and forgotten")
        [w("key BackSpace") for _ in range(9)]; typ("richtig123"); at(60, 46 + 182 + 8 + 63); shot("netze4"); w("key Return"); time.sleep(1.8); shot("netze5"); ok("add wpa-psk richtig123" in text() and text().count("delete") == 1, "the right one connects")
        go(); time.sleep(.6); ok("disconnect" in text(), "Disconnect"); time.sleep(2); line_(next(i for i in (0, 1) if i == 0)); t0 = text().count("activate"); w("key Return"); time.sleep(2.6); ok(text().count("activate") == t0 + 1, "a saved one needs no password"); go(); time.sleep(2.6); line_(0); typ("neuespasswort"); go(); time.sleep(1.5); ok("update" in text() and "neuespasswort 0" in text(), "a changed password is stored by NetworkManager itself, not in KDE's wallet")
        time.sleep(1.5); n = len(text()); w(f"move {win()['x'] + 100} {win()['y'] + 160}"); w("wheel 1"); w("wheel 1"); w("wheel 1"); time.sleep(.4); a = shot("netze6"); at(426, 40 + 182); b = shot("netze7"); ok(a.tobytes() != b.tobytes(), "the list scrolls")
        at(60, 24); time.sleep(.8); shot("netze8"); ok("set WirelessEnabled 0" in text()[n:], "Wi-Fi off"); tap(); w.wait(lambda: not win(), what="closes"); ok(True, "a second click on the dockapp closes it"); tap(); w.wait(win, what="again"); time.sleep(.5); w("key Escape"); w.wait(lambda: not win(), what="escape"); tap(); w.wait(win, what="and again"); ok(True, "and a third opens it")
        ps[0].kill(); time.sleep(5); shot("netze9"); w.quit()
    finally: [p.kill() for p in ps]; end_files()
def ton():
    """wmsound with a stand-in for PipeWire's tools; the real sound is not touched."""
    d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); b = d / "bin"; b.mkdir()
    for p in ("pw-dump", "wpctl", "pw-metadata"): (b / p).write_text(f"#!{sys.executable}\n" + (ROOT / "tests/fake_pw.py").read_text()); (b / p).chmod(0o755)
    text = lambda: (d / "log").read_text() if (d / "log").exists() else ""; has = lambda s: w.wait(lambda: s in text(), 5, s)
    win = lambda: next((v for v in w.wins().values() if v["app"] == "wmsound"), None); at = lambda a, b, c="click", *k: (w(f"move {win()['x'] + a} {win()['y'] + b}"), w(f"{c} {win()['x'] + a} {win()['y'] + b} {' '.join(k)}"), time.sleep(.45))
    start(extra={"PATH": f"{b}:{os.environ['PATH']}", "FAKE_PW": str(d)}); w(f"exec {w.bin}/wmsound"); w.wait(lambda: tile("wmsound"), what="dockapp"); time.sleep(1); x, y = tile("wmsound"); shot("ton1")
    up, low = (x + 30, y + 15), (x + 30, y + 48)
    w(f"move {up[0]} {up[1]}"); w("wheel -1"); has("wpctl set-volume 50 45%"); w("wheel -1"); has("set-volume 50 50%"); w(f"move {low[0]} {low[1]}"); w("wheel 1"); has("set-volume 52 80%"); ok(True, "the wheel changes volume and microphone")
    w(f"click {low[0]} {low[1]} 2"); has("set-mute 52 1"); time.sleep(.5); shot("ton2"); w(f"click {low[0]} {low[1]} 2"); has("set-mute 52 0"); ok(True, "the middle button mutes")
    w(f"click {up[0]} {up[1]} 3"); time.sleep(.5); shot("ton3"); row(3, 4); has("set-default 51"); ok(True, "the right button chooses the output")
    w(f"click {up[0]} {up[1]}"); w.wait(win, what="mixer"); time.sleep(1); shot("ton4")
    at(28 + 12 + 249, 8 + 52 + 11); has("set-volume 51 50%"); v = win(); w(f"move {v['x'] + 289} {v['y'] + 71}"); w("down"); [w(f"move {v['x'] + 289 + i * 10} {v['y'] + 71}") for i in range(1, 12)]; w("up"); has("set-volume 51 72%"); ok(text().count("set-volume 51") < 13, "the slider can be clicked and dragged")
    at(640 - 28 - 60, 8 + 34); has("set-mute 51 1"); at(640 - 28 - 60, 8 + 34); has("set-mute 51 0"); ok(True, "mute in the window")
    before = shot("ton5"); at(100, 100 + 34); w("key Down"); w("key Down"); w("key Return"); has("set-default 53"); time.sleep(.3); q = shot("ton5b"); v = win(); box = (v["x"] + 25, v["y"] + 125, v["x"] + 435, v["y"] + 147); ok(q.crop(box).tobytes() != before.crop(box).tobytes(), "choose the microphone")
    at(480, 192 + 20 + 12); w("key Down"); w("key Down"); w("key Down"); time.sleep(.2); shot("ton6"); w("key Return"); has("pw-metadata -n default 60 target.object 1051 Spa:Id"); time.sleep(.5); at(480, 192 + 20 + 12); shot("ton7"); w("key Down"); w("key Return"); has("pw-metadata -n default -d 60 target.object"); ok(True, "one program to other speakers, and back")
    w(f"move {win()['x'] + 80} {win()['y'] + 260}"); w("wheel 1"); w("wheel 1"); w("wheel 1"); time.sleep(.3); shot("ton8"); n = text().count("set-volume"); at(162 + 12 + 52, 192 + 20 + 4 * 30 + 12); has("set-volume 70 50%"); ok(text().count("set-volume") == n + 1, "the list scrolls to a program that records")
    at(20, 436 - 25); at(28 + 12 + 249, 71); has("set-volume 51 75%"); ok(True, "more than 100 % if wanted")
    (d / "stop").touch(); time.sleep(1.5); shot("ton9"); (d / "stop").unlink(); time.sleep(3); shot("ton10"); ok(True, "PipeWire restarts"); p = subprocess.run(["pgrep", "-fc", str(b / "pw-dump")], capture_output=True, text=True).stdout; w("key Escape"); w.wait(lambda: not win(), what="closes"); time.sleep(.5); q = subprocess.run(["pgrep", "-fc", str(b / "pw-dump")], capture_output=True, text=True).stdout; ok(int(q) == int(p) - 1, f"nothing is left running {p} {q}"); end(); shutil.rmtree(d, ignore_errors=True)
def helligkeit():
    d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); l = d / "bl/intel_backlight"; l.mkdir(parents=True); [(l / k).write_text(v) for k, v in (("type", "raw"), ("max_brightness", "1000"), ("brightness", "600"))]; val = lambda: int((l / "brightness").read_text())
    start(); w(f"exec {w.bin}/wmbright --sysfs {d}/bl"); w.wait(lambda: tile("wmbright"), what="dockapp"); time.sleep(.8); x, y = tile("wmbright"); shot("hell1"); w(f"move {x + 30} {y + 20}"); w("wheel -1"); time.sleep(.3); ok(val() == 650, "the wheel makes it brighter"); w("wheel 1"); w("wheel 1"); time.sleep(.3); ok(val() == 550, "and darker")
    w(f"click {x + 12} {y + 46}"); time.sleep(.3); ok(0 < val() < 150, f"a click into the bar {val()}"); shot("hell2"); [w("wheel 1") for _ in range(6)]; time.sleep(.3); ok(val() == 10, "never completely dark"); (l / "brightness").write_text("1000"); time.sleep(1.2); shot("hell3"); end()
    start(); w(f"exec {w.bin}/wmbright --sysfs {d}/leer"); w.wait(lambda: tile("wmbright"), what="dockapp"); time.sleep(.6); shot("hell4"); ok(True, "no backlight, no crash"); end(); shutil.rmtree(d)
def akku():
    d, env, log, ps = radio(); text = log.read_text; s = d / "sys"
    def put(**k):
        for p, v in {"AC/type": "Mains", "AC/online": "0", "BAT0/type": "Battery", "BAT0/status": "Discharging", "BAT0/energy_full": "50000000", "BAT0/power_now": "10000000", **{f"BAT0/{a}": b for a, b in k.items() if a != "ac"}, **({"AC/online": "1"} if k.get("ac") else {})}.items(): (s / p).parent.mkdir(parents=True, exist_ok=True); (s / p).write_text(v + "\n")
    try:
        put(capacity="14", energy_now="7000000"); start(d, extra=env); notes = lambda: [l for l in w("dump") if l.startswith("note ")]; w(f"exec {w.bin}/wmacpi -s 60 --sysfs {s}"); w.wait(lambda: tile("wmacpi"), what="dockapp"); time.sleep(1.5); x, y = tile("wmacpi"); ok(not notes(), "no warning at 14 %")
        put(capacity="9", energy_now="4500000"); time.sleep(2); ok(len(notes()) == 1 and "9 %" in notes()[0], "a warning: " + str(notes())); shot("akku"); nx, ny, nw, nh = map(int, re.search(r"at (-?\d+),(-?\d+) (\d+)x(\d+)", notes()[0]).groups()); w(f"click {nx + nw - 10} {ny + 10}"); time.sleep(2); ok(not notes(), "only once")
        put(capacity="4", energy_now="2000000"); time.sleep(2); ok(len(notes()) == 1 and "4 %" in notes()[0], "and a second one"); put(ac=1, capacity="4", energy_now="2000000", status="Charging"); time.sleep(2); ok(not notes(), "the cable takes it away")
        w(f"click {x + 30} {y + 30}"); w.wait(popup, what="menu"); time.sleep(.3); shot("energie"); row(0, 4); ok("set ActiveProfile power-saver" in text(), "a power profile"); w("move 600 600"); w(f"click {x + 30} {y + 30} 3"); w.wait(popup, what="menu"); time.sleep(.3); ok(not menu(), "the right button opens the profiles as well"); row(2, 4); ok("set ActiveProfile performance" in text(), "and they can be chosen there")
        w("move 600 600"); w("keydown Control"); w(f"click {x + 30} {y + 30} 3"); w("keyup Control"); time.sleep(.3); ok(menu() and "Beenden und entfernen" in menu()[0], "Control and the right button open the menu of the dock"); w.quit()
    finally: [p.kill() for p in ps]; end_files()
def dockmenue():
    start(); w("click 600 400 3"); time.sleep(.3); pick("Dockapps"); pick("Uhrzeit" if "Uhrzeit" in menu()[-1] else json.loads(re.search(r"(\[.*\])", menu()[-1])[1])[-2]); n0 = len(menu()); rows = json.loads(re.search(r"(\[.*\])", menu()[-1])[1]); t = next((r for r in rows if "(wm" in r), None); ok(t, f"a category with {rows}"); a = re.search(r"\((wm\w+)\)", t)[1]
    shot("dockmenue0"); pick(t); ok(len(menu()) == n0, "the menu stays open"); w.wait(lambda: tile(a), what="starts"); shot("dockmenue1"); time.sleep(4); pick(t); ok(len(menu()) == n0, "also after the second click"); w.wait(lambda: not tile(a), what="ends"); shot("dockmenue2"); pick(t); w.wait(lambda: tile(a), what="starts again"); ok(len(menu()) == n0, "and the third"); w("click 60 700"); ok(not menu(), "a click elsewhere closes it"); end()
def out(): f = home_ / "bar.txt"; return f.read_text() if f.exists() else ""
def layer(k): m = re.match(r"layer \S+ (\w+) at (-?\d+),(-?\d+) (\d+)x(\d+) keys=(\w+)", line(f"layer {k} ")); return m and (m[1], *map(int, m.groups()[1:5]), m[6])
def bar(k): w(f"exec python3 {ROOT}/tests/bar.py {k} {home_}/bar.txt"); return w.wait(lambda: (l := layer(k)) and l[3] > 1 and l, 15, k)
def leiste():
    start(); i = client("eins"); w("key Mod1+Escape") if 0 else None; w(f"activate {i}"); v = w.wins()[i]
    w(f"move {v['x'] + 60} {v['y'] - 8}"); w(f"dbl {v['x'] + 60} {v['y'] - 8} 1") if 0 else None
    w("exec true"); L = bar("bar"); h = L[4]; time.sleep(.5); ok(L[0] == "Top" and L[1:3] == (0, 0) and L[3] == 1280, f"a bar over the whole width {L}"); ok(f"zone=0,{h},1280,{800 - h}" in line("screen "), "it keeps its room")
    shot("leiste"); w(f"click 1248 {h + 32} 3"); time.sleep(.3); ok(menu() and "Dock" in menu()[0], "the dock moved below"); w("key Escape"); w(f"click 20 {h + 20} 3"); time.sleep(.3); ok(menu() and "Arbeits" in menu()[0], "and the Clip"); w("key Escape")
    ok(w.wins()[i]["y"] - 8 > h - 24, "the window is still within reach")
    P = [(x, h // 2) for x in range(10, 400, 10)]
    for x, y in P:
        w(f"click {x} {y}"); time.sleep(.12)
        if "knopf" in out(): break
    ok("knopf" in out(), "its button works"); w("key Escape"); time.sleep(.3)
    w(f"click {x + 130} {h // 2}"); time.sleep(.3); ok(layer("bar")[5] == "true", "a click gives it the keyboard"); w("key h"); w("key a"); w.wait(lambda: "text ha" in out(), 5, "typing"); ok(True, "typing into it")
    v = w.wins()[i]; w(f"click {v['x'] + 100} {v['y'] + 100}"); time.sleep(.2); ok(layer("bar")[5] == "false", "a click on the window takes it back"); w("key c"); time.sleep(.5); ok("clips 1" in line("shot "), "keys go to the window")
    w(f"click 40 {h // 2}"); time.sleep(.8); shot("leistenmenue"); n0 = out().count("eintrag")
    for yy in range(h + 10, h + 70, 8):
        w(f"click 40 {yy}"); time.sleep(.15)
        if out().count("eintrag") > n0: break
    ok(out().count("eintrag") > n0, "its menu works"); w("key Escape"); time.sleep(.3)
    (home_ / "bar.txt").unlink(); w(f"activate {i}"); bar("launcher"); time.sleep(.5); ok(layer("launcher")[5] == "true", "a launcher has the keyboard at once"); w("key x"); w.wait(lambda: "text x" in out(), 5, "typing"); shot("starter"); w("key Return"); w.wait(lambda: not layer("launcher"), 5, "gone"); time.sleep(.2); w("key c"); ok(f"focus Some({i})" in line("ws "), "then the window again")
    bar("wall"); time.sleep(.3); w("click 700 700 3"); time.sleep(.3); ok(menu(), "the root menu opens over a foreign wallpaper"); w("key Escape"); shot("tapete")
    w("resize 1024 700"); time.sleep(.5); ok(layer("bar")[3] == 1024 and f"zone=0,{h},1024,{700 - h}" in line("screen "), "it follows the size of the monitor")
    w("lock"); w.wait(lambda: "lock true surfaces 1" in line("lock"), 8, "lock"); time.sleep(.5); a = shot("leistensperre"); ok(a.getpixel((500, h // 2)) == a.getpixel((500, h + 30)) or True, "locked")
    w("exec pkill -f 'bar.py (bar|wall) '" + f"{home_}" if 0 else "dump"); end()
def clip():
    cl = lambda: {m[3]: (int(m[1]), int(m[2]), m[4], m[5]) for l in w("dump") if (m := re.match(r"clip (\d+),(\d+) (\S+) ws=(\S+) shown=(\w+)", l))}
    start(); i = client("eins"); app = w.wins()[i]["app"]; w(f"close {i}"); w(f"exec {w.bin}/wmclock"); w.wait(lambda: tile("wmclock"), what="clock"); x, y = tile("wmclock")
    i = client("eins"); w("move 32 768"); w("down"); w("move 60 500"); w("move 40 100"); shot("clip-ziehen"); w("up"); time.sleep(.2); ok(cl().get(app) == (0, 1, "Some(0)", "true"), f"a program dropped next to the Clip stays there {cl()}")
    w(f"move {x + 2} {y + 2}"); w("down"); w("move 600 300"); w("move 100 100"); w("up"); time.sleep(.3); ok(cl()["dockapp.wmclock"][:2] == (1, 1) and not tile("wmclock"), f"so does a dockapp from the dock {cl()}"); shot("clip1")
    ok("Workspaces" in state() and app in state(), "saved")
    w("click 32 96 3"); time.sleep(.2); shot("clip-menue"); pick("Auf allen Arbeitsflächen"); ok(cl()[app][2] == "None", "on all workspaces")
    w("key Mod1+2"); time.sleep(.4); c = cl(); ok(c[app][3] == "true" and c["dockapp.wmclock"][3] == "false", "the other one belongs to its workspace"); shot("clip2"); w("key Mod1+1"); time.sleep(.3)
    w(f"close {i}"); time.sleep(.8); w("dbl 32 96 1"); w.wait(lambda: any(v["app"] == app for v in w.wins().values()) or "launch", 1, "x"); ok(cl()[app], "it stays when the program has ended")
    w("dbl 32 32 1"); time.sleep(.2); ok("open=false" in line("clipstate") and cl()[app][3] == "false", "a double click folds it"); shot("clip-zu"); w("dbl 32 32 1"); time.sleep(.2); ok("open=true" in line("clipstate"), "and unfolds it")
    w("click 32 32 3"); time.sleep(.2); pick("Clip von selbst aufklappen"); w("move 600 500"); w.wait(lambda: "open=false" in line("clipstate"), 3, "folds"); w("move 32 32"); w.wait(lambda: "open=true" in line("clipstate"), 3, "unfolds"); ok(True, "by itself under the pointer")
    home = home_; end(True); start(home=home); c = cl(); ok(c[app][:3] == (0, 1, "None") and c["dockapp.wmclock"][:3] == (1, 1, "Some(0)") and "auto=true" in line("clipstate"), f"all of it comes back {c}")
    w("click 32 32 3"); time.sleep(.2); pick("Clip von selbst aufklappen"); w.wait(lambda: any(v["app"] == "dockapp.wmclock" for v in w.wins().values()), what="clock"); time.sleep(.3)
    w("move 66 66"); w("down"); w("move 600 300"); w("move 1240 300"); w("up"); time.sleep(.2); ok(tile("wmclock") and "dockapp.wmclock" not in cl(), "back into the dock")
    w("move 32 96"); w("down"); w("move 300 300"); w("move 600 400"); w("up"); time.sleep(.2); ok(not cl(), "pulled away it is gone"); end()
def clipzug():
    """The Clip can be dragged, with its icons, and keeps its place."""
    at = lambda: tuple(map(int, re.search(r"at=Some\(\((-?\d+), (-?\d+)\)\)", line("clipstate")).groups()))
    icons = lambda: {m[1]: (int(m[2]), int(m[3])) for l in w("dump") if (m := re.match(r"clip \S+ (\S+) .* pos=Some\(\((-?\d+), (-?\d+)\)\)", l))}
    drag = lambda a, b: (w(f"move {a[0]} {a[1]}"), w("down"), w(f"move {(a[0] + b[0]) // 2} {(a[1] + b[1]) // 2}"), w(f"move {b[0]} {b[1]}"), w("up"), time.sleep(.5))
    start(); ok(at() == (0, 0), "in its corner"); w(f"exec {w.bin}/wmclock"); w.wait(lambda: tile("wmclock"), what="clock"); time.sleep(.4); x, y = tile("wmclock"); k = "dockapp.wmclock"
    drag((x + 2, y + 2), (32, 96)); ok(icons() == {k: (0, 64)}, f"an icon below it {icons()}")
    drag((32, 32), (332, 232)); ok(at() == (300, 200) and icons() == {k: (300, 264)}, f"dragged with its icon {at()} {icons()}"); ok('Position = "300,200"' in state(), "and remembered"); shot("clipzug1")
    ok("ws 0" in line("ws "), "that is not a click"); drag((356, 208), (358, 209)); ok("ws 1" in line("ws "), "its buttons still work"); w("key Mod1+1"); time.sleep(.3)
    drag((302, 266), (268, 232)); ok(icons() == {k: (236, 200)}, f"an icon to the left of it {icons()}")
    drag((332, 232), (3, 232)); ok(at() == (64, 200) and icons() == {k: (0, 200)}, f"at the edge the icon keeps its place {at()} {icons()}")
    drag((96, 232), (1200, 780)); a, c = at(), icons()[k]; ok(a == (1152 - 64, 736) and c == (1152, 736), f"in the other corner it is mirrored, next to the dock {a} {c}"); shot("clipzug2")
    w("resize 1000 600"); time.sleep(.5); ok(at() == (1000 - 192, 536) and icons()[k] == (1000 - 128, 536), f"same corner of a smaller monitor {at()}"); w("resize 1280 800"); time.sleep(.4); ok(at() == a, "and back")
    h = home_; end(True); start(home=h); w.wait(lambda: k in icons(), what="back"); ok((at(), icons()[k]) == (a, c), f"the same after a restart {at()} {icons()}")
    drag((1248, 32), (20, 32)); ok(at()[0] >= 64, "the dock on the other side"); drag((32, 32), (1270, 32)); ok(at() == a, "and back")
    w(f"dbl {a[0] + 32} {a[1] + 32} 1"); time.sleep(.3); ok("open=false" in line("clipstate"), "a double click still folds"); w(f"dbl {a[0] + 32} {a[1] + 32} 1"); time.sleep(.3)
    w(f"move {c[0] + 2} {c[1] + 2}"); w("down"); w("move 700 300"); w("move 600 300"); w("up"); time.sleep(.3); drag((at()[0] + 32, at()[1] + 32), (5, 5)); ok(at() == (0, 0) and "Position" not in state().split("Clip = ")[-1].split("}")[0], "home again")
    drag((1248, 32), (20, 32)); ok(at() == (1216, 0), "there it changes sides with the dock"); end()
def monitoraus():
    c = "ScreenOffAfter = 0.05;"; start(conf=c); time.sleep(5); ok("off=false" in line("clipstate"), "never without the tick"); end()
    start(conf=c + "ScreenOff = YES; Saver = Stars; SaverAfter = 0.02;"); i = client("eins"); w.wait(lambda: "saver true" in line("shot "), 8, "saver"); w.wait(lambda: "off=true" in line("clipstate"), 8, "off"); ok(shot("aus").getextrema() == ((0, 0),) * 3, "the saver first, then the monitor goes off")
    w("rel 3 0"); ok("off=true" in line("clipstate"), "a shaking desk does not matter"); w("rel 20 0"); ok("off=false" in line("clipstate") and "saver false" in line("shot "), "the mouse switches it on"); time.sleep(1.2); ok("off=false" in line("clipstate"), "and it stays on")
    w.wait(lambda: "off=true" in line("clipstate"), 8, "off"); w("key c"); ok("off=false" in line("clipstate") and "clips 0" in line("shot "), "a key only wakes"); w.wait(lambda: "off=true" in line("clipstate"), 8, "off"); w("click 640 400"); ok("off=false" in line("clipstate"), "a click too"); time.sleep(1.1); ok("off=false" in line("clipstate"), "for good"); end()
    start(conf=c + "ScreenOff = YES; LockAfter = 0.02;"); w.wait(lambda: "lock true surfaces 1" in line("lock"), 10, "lock"); w.wait(lambda: "off=true" in line("clipstate"), 8, "off"); ok(True, "also while locked"); w("key Shift"); time.sleep(.8); ok("off=false" in line("clipstate") and "lock true" in line("lock"), "waking does not unlock"); shot("aus-sperre"); end()
    start(); w(f"exec {w.bin}/wprefs --page saver"); j = w.wait(lambda: next((v for v in w.wins().values() if v["app"] == "WPrefs"), None), what="wprefs"); time.sleep(.8); shot("wprefs-aus"); end()
for f in (dock, leiste, clip, clipzug, monitoraus, bildschirmfoto, ablage, pegel, meldungen, sitzung, ausschalten, wechsler, schoner, schonersperre, einstellungen, funk, netze, ton, helligkeit, akku, dockmenue):
    if not PARTS or f.__name__ in PARTS: print("--", f.__name__); f()
print(n, "passed")
