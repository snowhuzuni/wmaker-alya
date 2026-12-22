"""On which monitor games open, and whether they can be moved. Needs wine and mingw.
Usage: python3 tests/game_monitor.py PICTURE_DIR [DIR_OF_OTHER_BINARIES]"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = bad = 0
OLD = len(sys.argv) > 2
def ok(c, what):
    global n, bad
    n += 1; bad += not c; print("ok  " if c else "FEHLT", what, flush=True)
    if not c: print(*[l for l in w("dump") if l.startswith("win")], sep="\n")
pre = OUT / "prefix"; exe = OUT / "spiel.exe"
subprocess.run(["x86_64-w64-mingw32-gcc", "-O1", "-o", exe, ROOT / "tests/spiel.c", "-lgdi32"], check=True)
w = WM(profile=os.path.relpath(sys.argv[2], ROOT / "target") if OLD else "release", size="1920x1080", sizes=["2560x1440"], extra=dict(WINEPREFIX=pre.resolve(), WINEDEBUG="-all", WINEDLLOVERRIDES="mscoree,mshtml="))
LEFT, MAIN = (0, 0, 1920, 1080), (1920, 0, 2560, 1440)
print(*[l for l in w("dump") if not l.startswith("win")][:6], sep="\n")
win = lambda: next((v for v in w.wins().values() if "spiel" in v["app"].lower() or "spiel" in v["title"]), None)
place = lambda: (lambda v: v and (v["x"], v["y"], v["w"], v["h"]))(win())
def soon(p):
    end = time.time() + 5
    while time.time() < end and place() != p: time.sleep(.1)
    time.sleep(1.2); return place() == p
cmds = w.tmp / "cmds"
def start(i):
    cmds.write_text(""); w(f"exec wine {exe.resolve()} {i} {cmds} > {w.tmp}/spiel.out 2>&1"); w.wait(win, 120, "spiel"); time.sleep(1.5)
def say(i):
    with cmds.open("a") as f: f.write(f"{i}\n")
w.wait(lambda: "DISPLAY=:" in (w.tmp / "log").read_text())
w("move 500 500"); start(0); print((w.tmp / "spiel.out").read_text())
out = [l for l in (w.tmp / "spiel.out").read_text().splitlines() if l.startswith("monitor")]
main, left = (0, 1) if "0,0 2560,1440" in out[0] else (1, 0)
ok(soon(MAIN if main == 0 else LEFT), "the game opens where it wants to, although the pointer is on the left monitor")
w(f"shot {OUT}/start.png"); say(left); ok(soon(LEFT), "its own setting moves it to the left monitor"); say(main); ok(soon(MAIN), "and back to the main one")
w(f"shot {OUT}/zurueck.png"); ok(win()["full"] == "true", "still fullscreen")
w(f"close {win()['id']}"); w.wait(lambda: not win(), 10, "close")
w("move 2500 700"); start(left); ok(soon(LEFT), "a game set to the left monitor opens there, with the pointer on the main one")
if not OLD:
    w(f"toscreen {win()['id']} 1"); ok(soon(MAIN), "the window menu moves it"); w(f"toscreen {win()['id']} 0"); ok(soon(LEFT), "and back")
w(f"close {win()['id']}"); w.quit(); subprocess.run(["wineserver", "-k"], env=dict(os.environ, WINEPREFIX=str(pre.resolve())))
print(n - bad, "passed,", bad, "failed"); sys.exit(bool(bad))
