"""The program launcher (Super+Space) and the window switcher. Usage: python3 tests/launcher.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); apps = home / ".local/share/applications"; apps.mkdir(parents=True); (home / "leer").mkdir()
def app(id, name, cmd, more=""): (apps / f"{id}.desktop").write_text(f"[Desktop Entry]\nType=Application\nName={name}\nExec={cmd}\n{more}")
app("malen", "Pinsel", f"touch {home}/malen-lief", "GenericName=Image editor\nGenericName[de]=Bildbearbeitung\nKeywords=paint;draw;\nIcon=gimp\n")
app("pingu", "Pingu", f"touch {home}/pingu-lief"); app("geheim", "Pinselgeheim", "true", "NoDisplay=true\n"); app("sehrlang", "Zz " + "sehr langer Name " * 8, "true")
for i in range(20): app(f"fuell{i}", f"Programm {i:02}", "true")
extra = {"XDG_DATA_DIRS": home / "leer"}; conf = home / "GNUstep/Defaults/WindowMaker"; state = home / "GNUstep/Defaults/WMState"
w = WM(profile="release", home=home, extra=extra)
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
def line(): return next((l for l in w("dump") if l.startswith("launcher")), "")
def typ(s):
    for c in s: w("key " + {" ": "space"}.get(c, c))
S = "key Mod4+space"
w(S); time.sleep(.6); ok("sel=0 of 23" in line() and "geheim" not in line(), "Super+Space opens it, hidden programs are missing"); w(f"shot {OUT}/starter1.png")
w(S); ok(not line(), "and closes it"); w(S); typ("pin"); time.sleep(.5); ok("['" not in line() and '["Pingu", "Pinsel"]' in line(), "by name"); w(f"shot {OUT}/starter2.png")
typ("s"); ok('["Pinsel"]' in line(), "more letters, fewer programs"); w("key Return"); w.wait((home / "malen-lief").exists, what="start"); ok(not line(), "Return starts it, the panel is gone")
ok('LauncherRecent = (' in state.read_text() and "malen" in state.read_text(), "remembered"); w(S); ok('["Pinsel", "Pingu"' in line(), "used lately comes first")
typ("bildbe"); ok('["Pinsel"]' in line(), "what it is for, in German"); w("key Escape"); ok('launcher ""' in line(), "Escape empties the search"); typ("paint"); ok('["Pinsel"]' in line(), "and in English")
w("key Escape"); w("key Escape"); ok(not line(), "then it closes"); w(S)
for _ in range(12): w("key Down")
ok("sel=12" in line(), "arrow keys"); w(f"shot {OUT}/starter3.png"); w("key Up"); w("wheel 1"); ok("sel=12" in line(), "and the wheel"); w("key Escape"); w(S)
typ("touch"); w("key space"); typ("befehl"); ok('command=Some("touch befehl")' in line(), "nothing is called like that, but it is a command"); w(f"shot {OUT}/starter4.png"); w("key Return"); w.wait((home / "befehl").exists, what="command")
w(S); typ("qqqq"); ok("command=None" in line(), "nonsense"); w("key Return"); ok(line(), "does nothing"); w("click 100 600"); ok(not line(), "a click beside it closes it")
w(S); typ("pingu"); time.sleep(.3); from PIL import Image; w(f"shot {OUT}/p.png"); im = Image.open(OUT / "p.png").convert("RGB"); ys = [y for y in range(200, 700) if all(im.getpixel((x, y)) == (255, 255, 255) for x in range(780, 800))]
w(f"click 700 {ys[-1] - 5}"); w.wait((home / "pingu-lief").exists, what="click"); ok(True, "a click starts as well")
w.quit(); w = WM(profile="release", home=home, extra=extra); w(S); ok('["Pingu", "Pinsel"' in line(), "the order survives a restart"); w("key Escape"); conf.parent.mkdir(exist_ok=True, parents=True)
conf.write_text("{ Launcher = NO; FocusNextKey = \"Shift+Tab\"; }"); time.sleep(1.3); w(S); ok(not line(), "switched off")
for t in ("eins", "zwei"):
    w(f"exec python3 {ROOT}/tests/clip_client.py {t} {home}/{t}.txt"); w.wait(lambda: any(v["app"] == t for v in w.wins().values()), what=t)
time.sleep(.5); ids = {v["app"]: v["id"] for v in w.wins().values()}; foc = lambda: w("dump")[0]
ok(f"Some({ids['zwei']})" in foc(), "two windows"); w("keydown Shift"); w("key Tab"); ok(f"Some({ids['zwei']})" in foc(), "Shift+Tab as a shortcut shows the choice"); w(f"shot {OUT}/wechsler.png"); w("keyup Shift"); ok(f"Some({ids['eins']})" in foc(), "and letting go of Shift takes it")
w.quit(); log = (home / "log").read_text(); assert "panicked" not in log, log[-2000:]; print(n, "passed"); shutil.rmtree(home)
