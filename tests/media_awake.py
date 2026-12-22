"""No screen saver, lock or dark monitor while something plays. Usage: python3 tests/media_awake.py"""
from wmtest import *
n = 0
def ok(c, what):
    global n
    assert c, what + "\n" + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
line = lambda s: next((l for l in w("dump") if l.startswith(s)), "")
saver = lambda: "saver true" in line("shot "); locked = lambda: "lock true" in line("lock "); dark = lambda: "off=true" in line("clipstate")
def start(conf):
    global w, home, log
    home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); (home / "GNUstep/Defaults").mkdir(parents=True); (home / "GNUstep/Defaults/WindowMaker").write_text("{ WindowPlacement = auto; " + conf + " }"); log = home / "player"; log.write_text(""); w = WM(profile="release", home=home)
def end(): w.quit(); shutil.rmtree(home, ignore_errors=True)
def player(name, st): w(f"exec python3 {ROOT}/tests/fake_player.py {name} {st} {log}"); w.wait(lambda: f"{name} da" in log.read_text(), what=name)
def bus(*a): w(f"exec dbus-send --session --type=method_call --dest=org.mpris.MediaPlayer2.film /org/mpris/MediaPlayer2 org.mpris.MediaPlayer2.Player.{a[0]}")
ALL = 'Saver = Stars; SaverAfter = "0.15"; SaverLockAfter = "0.05"; ScreenOff = YES; ScreenOffAfter = "0.3"; LockAfter = "0.25";'
start(ALL); player("film", "Playing"); w("rel 30 0"); time.sleep(24); ok(not (saver() or locked() or dark()), "while a film plays nothing happens")
bus("Pause"); t = time.time(); w.wait(saver, 20, "saver"); ok(time.time() - t > 6, f"paused, the time starts anew ({time.time() - t:.0f} s)"); w.wait(locked, 10, "lock"); ok(True, "and then it locks"); end()
start(ALL); player("film", "Paused"); w("rel 30 0"); w.wait(saver, 14, "saver"); ok(True, "a paused player does not count"); end()
start(ALL); player("kdeconnect.phone", "Playing"); w("rel 30 0"); w.wait(saver, 14, "saver"); ok(True, "nor does the phone"); end()
start('LockAfter = "0.15"; SaverAfter = 0;'); player("film", "Playing"); w("rel 30 0"); time.sleep(16); ok(not locked(), "no lock without the saver either"); bus("Stop"); w.wait(locked, 20, "lock"); ok(True, "it locks after the end"); end()
start('Saver = Stars; SaverKey = "Mod4+S"; SaverAfter = 0; SaverLockAfter = "0.1";'); player("film", "Playing"); w("rel 30 0"); time.sleep(7); w("key Mod4+s"); time.sleep(12); ok(saver() and not locked(), "a saver started by hand does not lock during a film"); bus("Pause"); w.wait(locked, 20, "lock"); ok(saver(), "but after it"); end()
# org.freedesktop.ScreenSaver, as browsers use it
ASK = """import dbus, sys, time, os
b = dbus.SessionBus(); o = dbus.Interface(b.get_object("org.freedesktop.ScreenSaver", sys.argv[1]), "org.freedesktop.ScreenSaver"); c = o.Inhibit("test", "film"); open(sys.argv[2], "w").write(str(int(c)))
while not os.path.exists(sys.argv[2] + ".stop"): time.sleep(.1)
if sys.argv[3] == "ask": o.UnInhibit(c); time.sleep(60)
"""
for path, how in (("/org/freedesktop/ScreenSaver", "ask"), ("/ScreenSaver", "leave")):
    start(ALL); (home / "ask.py").write_text(ASK); w(f"exec python3 {home}/ask.py {path} {home}/c {how}"); w.wait((home / "c").exists, what="cookie"); w("rel 30 0"); time.sleep(16); ok(not (saver() or locked()), f"a program may ask for it at {path}"); (home / "c.stop").touch(); w.wait(saver, 22, "saver"); ok(True, "until it takes that back" if how == "ask" else "or is gone"); end()
# players without MPRIS: only their sound in PipeWire
def pw(state): (d / "new").write_text('[{"id": 1, "info": {"state": "%s", "props": {"media.class": "Stream/Output/Audio"}}}]' % state); (d / "new").rename(d / "state")
d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-pw-")); (d / "pw-dump").write_text(f"#!/bin/sh\ncat {d}/state\n"); (d / "pw-dump").chmod(0o755); pw("running"); os.environ["PATH"] = f"{d}:{os.environ['PATH']}"
start(ALL); w("rel 30 0"); time.sleep(24); ok(not (saver() or locked() or dark()), "a player that only makes sound"); pw("idle"); w.wait(saver, 22, "saver"); w.wait(locked, 10, "lock"); ok(True, "paused, saver and lock come"); end(); shutil.rmtree(d)
print(n, "ok")
