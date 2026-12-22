"""Sleeps when there is nothing to do, keys for players, touchpad gestures. Usage: python3 tests/idle.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); (home / "GNUstep/Defaults").mkdir(parents=True)
(home / "GNUstep/Defaults/WindowMaker").write_text('{ WindowPlacement = auto; SaverAfter = 0; HotCorners = YES; HotCornerDelay = 300; HotCornerActions = ("touch ecke", None, None, None); }')
w = WM(profile="release", home=home)
def ok(c, what):
    global n
    assert c, what + "\n" + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
def tree(p):
    r = []
    for q in filter(str.isdigit, os.listdir("/proc")):
        try:
            if open(f"/proc/{q}/stat").read().rsplit(")", 1)[1].split()[1] == str(p): r += [q, *tree(q)]
        except OSError: pass
    return r
def pid(name): return next(p for p in tree(w.p.pid) if open(f"/proc/{p}/comm").read().strip() == name)
def wakes(p, t=5):
    f = lambda: sum(int(l.split()[1]) for k in os.listdir(f"/proc/{p}/task") for l in open(f"/proc/{p}/task/{k}/status") if l.startswith("voluntary"))
    a = f(); time.sleep(t); return (f() - a) / t
line = lambda s: next((l for l in w("dump") if l.startswith(s)), "")
tile = lambda a: next(((1280 - 64, 64 * int(m[1])) for l in w("dump") if (m := re.match(rf"dock (\d+) dockapp.{a} ", l))), None)
time.sleep(5); me = pid("wmaker-alya"); w("move 600 400"); time.sleep(2); v = wakes(me); ok(v < 12, f"an idle desktop sleeps ({v:.0f} wakeups per second)")
w("key Mod1+2"); ok("osd Some" in line("shot "), "the name of the workspace appears"); time.sleep(1.4); ok("osd None" in line("shot "), "and goes away without any event"); w("key Mod1+1"); time.sleep(1.2)
w("move 0 0"); time.sleep(.9); ok((home / "ecke").exists(), "a hot corner fires while the pointer rests"); w("move 600 400")
v = wakes(me); ok(v < 12, f"asleep again ({v:.0f})")
# players
log = home / "player"; log.write_text(""); t = lambda: log.read_text().split("\n")[:-1]
w("key XF86AudioPlay"); time.sleep(.5); ok("Musik" in line("shot "), "without a player the display says so"); time.sleep(1.4)
def player(name, st): w(f"exec python3 {ROOT}/tests/fake_player.py {name} {st} {log}"); w.wait(lambda: f"{name} da" in t(), what=name)
def key(k): m = len(t()); w(f"key {k}" if k[0] == "#" else f"key XF86Audio{k}"); w.wait(lambda: len(t()) > m, 3, k); return t()[-1]
player("eins", "Paused"); player("zwei", "Playing")
ok(key("Next") == "zwei Next" and key("Prev") == "zwei Previous", "the one that plays gets the keys")
ok(key("Play") == "zwei PlayPause" and key("Play") == "zwei PlayPause", "pause and on again reach the same player")
ok(key("#209") == "zwei Pause" and key("Stop") == "zwei Stop", "the keys of headsets")
w("lock"); w.wait(lambda: "lock true" in line("lock "), what="lock"); time.sleep(.5); ok(key("Play") == "zwei PlayPause", "also while locked"); w.quit()
# battery: its text rests after two rounds, and runs again under the pointer
s = home / "sys"
for p, v in {"AC/type": "Mains", "AC/online": "0", "BAT0/type": "Battery", "BAT0/status": "Discharging", "BAT0/capacity": "60", "BAT0/energy_now": "30000000", "BAT0/energy_full": "50000000", "BAT0/power_now": "10000000"}.items(): (s / p).parent.mkdir(parents=True, exist_ok=True); (s / p).write_text(v)
w = WM(profile="release", home=home); w(f"exec {w.bin}/wmacpi --sysfs {s}"); w.wait(lambda: tile("wmacpi"), what="dockapp"); time.sleep(1); p = pid("wmacpi"); v = wakes(p, 3); ok(v > 8, f"the text of the battery runs ({v:.0f})")
f = home / "GNUstep/Defaults/wmacpi"; look = lambda: (w(f"shot {OUT}/t.png"), Image.open(OUT / "t.png").convert("RGB").crop((1220, y0 + 48, 1276, y0 + 60)).tobytes())[1]; y0 = tile("wmacpi")[1]
time.sleep(10); seen = {look() for _ in range(14) if not time.sleep(.5)}; ok(len(seen) > 3, "and goes on by itself")
def switch():
    x, y = tile("wmacpi"); w(f"click {x + 30} {y + 30}"); m = w.wait(lambda: next((re.search(r"at (-?\d+),(-?\d+) (\d+)x(\d+)", l) for l in w("dump") if l.startswith("popup")), None), what="menu"); time.sleep(.3); w(f"shot {OUT}/menue.png")
    a, b, c, d = map(int, m.groups()); w(f"move {a + 20} {b + d - 14}"); w(f"click {a + 20} {b + d - 10}"); time.sleep(.5); w("move 600 400")
switch(); ok("NO" in f.read_text(), "its menu switches that off"); time.sleep(16); v = wakes(p); ok(v < 3 and len({look() for _ in range(4) if not time.sleep(.5)}) == 1, f"then the text rests ({v:.1f})"); w(f"shot {OUT}/akku.png"); x, y = tile("wmacpi"); w(f"move {x + 30} {y + 40}"); v = wakes(p, 3); ok(v > 8, f"the pointer lets it run again ({v:.0f})"); w(f"shot {OUT}/akku-laeuft.png"); w("move 600 400"); switch(); ok("YES" in f.read_text(), "and on again")
# gestures
g = home / "gesten"; w(f"exec python3 {ROOT}/tests/gesture_client.py {g}"); i = w.wait(lambda: next((v for v in w.wins().values() if v["title"] == "gesten"), None), 15, "window"); time.sleep(1)
w(f"move {i['x'] + 100} {i['y'] + 100}"); time.sleep(.2); w("pinch 1.5"); w.wait(g.exists, 4, "pinch"); ok("1.50" in g.read_text(), "two fingers on the touchpad reach the program under the pointer")
w("move 5 700"); g.unlink(); w("pinch 2"); time.sleep(.5); ok(not g.exists(), "but only that one"); w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "ok")
