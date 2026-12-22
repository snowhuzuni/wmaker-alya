"""The saver starts some minutes after Super+L. Usage: python3 tests/locked_saver.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
def start(c):
    global w, home, conf
    home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); conf = home / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True); conf.write_text("{ " + c + " }")
    w = WM(profile="release", home=home)
def end(): w.quit(); shutil.rmtree(home, ignore_errors=True)
def line(c): return next(l for l in w("dump") if l.startswith(c))
def saver(): return "saver true" in line("shot ")
def locked(): return line("lock ").startswith("lock true")
def ok(c, what):
    global n
    assert c, what + "\n" + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def lockscreen(): w("key Mod4+l"); w.wait(locked, 8, "lock")
start('Saver = Matrix; SaverAfter = 0; SaverWhenLocked = "0.06";'); time.sleep(6); ok(not saver(), "never without the lock")
lockscreen(); t = time.time(); time.sleep(1); ok(not saver(), "not at once"); w(f"shot {OUT}/sperre.png")
w.wait(saver, 8, "saver"); ok(3 <= time.time() - t < 6.5 and locked(), f"after {time.time() - t:.1f} s, still locked"); time.sleep(2); w(f"shot {OUT}/schoner.png")
w("rel 30 0"); time.sleep(.4); ok(not saver() and locked(), "the mouse brings back the password"); w(f"shot {OUT}/zurueck.png")
for _ in range(10): w("key a"); time.sleep(.5)
ok(not saver(), "typing puts it off"); w.wait(saver, 8, "again"); ok(locked(), "and it comes again"); end()
start('SaverAfter = 0; SaverWhenLocked = 0;'); lockscreen(); time.sleep(6); ok(not saver(), "0: not by itself"); end()
start('SaverAfter = "0.06"; SaverWhenLocked = 10; SaverLockAfter = 0;'); lockscreen(); w.wait(saver, 8, "usual"); ok(True, "the usual time counts over the lock too"); end()
start('LockAfter = "0.08"; SaverAfter = 0; SaverWhenLocked = "0.06";'); w.wait(locked, 12, "lock"); ok(not saver(), "locked by itself: no saver yet"); time.sleep(1); ok(not saver(), "it counts from the lock"); w.wait(saver, 8, "saver"); ok(True, "and then starts"); end()
for p, x, y, mx, my in (("saver", 640, 168, 864, 558), ("lock", 250, 202, 478, 593)):
    start(""); w(f"exec {w.bin}/wprefs --page {p}"); app = lambda: next((v for v in w.wins().values() if v["app"] == "WPrefs"), None); w.wait(app, 10, "wprefs"); time.sleep(1.2); w(f"shot {OUT}/seite-{p}.png"); q = app()
    w(f"click {q['x'] + x} {q['y'] + 90 + y + 12}"); time.sleep(.5); w(f"shot {OUT}/auswahl-{p}.png"); w(f"click {mx} {my}"); time.sleep(.4); w(f"click {q['x'] + 588} {q['y'] + q['h'] - 23}"); time.sleep(1.2)
    ok(re.search(r'SaverWhenLocked = "?10"?;', conf.read_text()), f"10 minutes chosen and saved on the page {p}"); end()
print(n, "passed")
