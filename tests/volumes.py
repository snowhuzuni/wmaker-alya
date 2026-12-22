"""The dockapp for USB sticks, with an imitated UDisks2. Usage: python3 tests/volumes.py PICTURE_DIR"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
def ok(c, what):
    global n
    assert c, what + "\n" + log.read_text() + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); b = d / "bin"; b.mkdir(); log = d / "disks.log"; opened = d / "opened"; opened.touch()
(b / "xdg-open").write_text(f'#!/bin/sh\necho "$1" >> {opened}\n'); (b / "xdg-open").chmod(0o755)
bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, text=True); a = bus.stdout.readline().strip(); env = {"DBUS_SYSTEM_BUS_ADDRESS": a, "PATH": f"{b}:{os.environ['PATH']}"}
fake = subprocess.Popen([sys.executable, str(ROOT / "tests/fake_disks.py"), str(log)], stdin=subprocess.PIPE, text=True, env=dict(os.environ, HOME=str(d), **env))
while not log.exists() or "ready" not in log.read_text(): time.sleep(.05)
def do(*l): fake.stdin.write(" ".join(l) + "\n"); fake.stdin.flush(); time.sleep(.6)
w = WM(profile="release", home=d, extra=env)
def tile(): return next(((int(m[1]), int(m[2])) for l in w("dump") if (m := re.match(r"win \d+ app=dockapp.wmvolume .* at (-?\d+),(-?\d+) ", l))), None)
def there(): return any("dockapp.wmvolume" in l for l in w("dump"))
def dock(): return {m[2]: (int(m[1]), (int(m[3]), int(m[4]))) for l in w("dump") if (m := re.match(r"dock (-?\d+) dockapp\.(\w+) .* pos=Some\(\((-?\d+), (-?\d+)\)\)", l))}
def last(): v = dock(); return "wmvolume" in v and v["wmvolume"][0] == max(s for s, _ in v.values())
def saved(): return "wmvolume" in (d / "GNUstep/Defaults/WMState").read_text()
def shot(x): w(f"shot {OUT}/{x}.png"); return Image.open(OUT / f"{x}.png").convert("RGB")
try:
    for a in ("wmclock", "wmcpuwatch"): w(f"exec {w.bin}/{a}"); w.wait(lambda: a in dock(), what=a)
    w(f"exec {w.bin}/wmvolume"); time.sleep(1.2); ok(not there() and "wmvolume" not in dock(), "nothing plugged in: no tile, and the built-in disk does not count")
    do("plug", "stick"); w.wait(there, what="tile"); time.sleep(.4); i = shot("usb1"); ok(last() and dock()["wmvolume"] == (3, (1216, 192)) and not saved(), "it sits below the last dockapp")
    w(f"exec {w.bin}/wmifinfo"); w.wait(lambda: "wmifinfo" in dock(), what="wmifinfo"); time.sleep(.3); ok(last() and dock()["wmifinfo"][0] == 3 and "wmifinfo" in (d / "GNUstep/Defaults/WMState").read_text() and not saved(), "a new dockapp goes above it")
    x, y = dock()["wmvolume"][1]; w(f"click {x + 25} {y + 25}"); w.wait(lambda: "stick0" in opened.read_text(), what="opened"); ok("mount stick0" in log.read_text(), "a click mounts and opens it"); time.sleep(.5); shot("usb2"); w("move 600 300"); w(f"click {x + 25} {y + 25}"); time.sleep(.6); ok(log.read_text().count("mount stick0") == 1 and opened.read_text().count("stick0") == 2, "another click only opens it")
    w(f"exec {w.bin}/wmvolume"); time.sleep(.6); ok(sum("win " in l and "wmvolume" in l for l in w("dump")) == 1, "a second one leaves at once")
    do("busy"); w("move 600 300"); w(f"click {x + 52} {y + 52}"); time.sleep(.8); ok("busy" in log.read_text() and "poweroff" not in log.read_text() and any("benutzt ihn noch" in l for l in w("dump") if l.startswith("note ")), "in use: says so and stays"); shot("usb3")
    do("free"); w("move 600 300"); w(f"click {x + 52} {y + 52}"); w.wait(lambda: not there(), what="gone"); time.sleep(.3); ok("unmount stick0\npoweroff stick" in log.read_text() and any("abgezogen" in l for l in w("dump") if l.startswith("note ")), "the button unmounts, switches off, and says so"); ok("wmvolume" not in dock() and len(dock()) == 3, "no empty tile is left"); shot("usb4")
    do("plug", "karte"); w.wait(there, what="card"); time.sleep(.4); shot("usb5"); ok(not any("abgezogen" in l for l in w("dump") if l.startswith("note ")), "the old message goes"); do("plug", "platte"); shot("usb6"); w("move 600 300"); w(f"click {x + 25} {y + 25}"); time.sleep(.5); shot("usb7")
    pop = [tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))][-1]; r = (pop[3] - 26) / 5
    def row(k): w(f"move {pop[0] + 30} {pop[1] + 30}"); w(f"click {pop[0] + 30} {int(pop[1] + 25 + r * k + r / 2)}"); time.sleep(.7)
    ok(True, "two drives: a menu"); row(2); ok("mount platte" in log.read_text(), "opens the chosen part"); w("move 600 300"); w(f"click {x + 25} {y + 25} 3"); time.sleep(.5); row(1); ok("eject karte" in log.read_text() and "poweroff karte" not in log.read_text(), "a card is ejected, the reader stays on")
    do("pull", "platte"); w.wait(lambda: not there(), what="pulled"); ok(True, "pulled out without asking: the tile goes")
    do("plug", "stick"); w.wait(there, what="again"); time.sleep(.3); x, y = dock()["wmvolume"][1]; w(f"move {x + 1} {y + 1}") ; w("down 1"); w("move 600 400"); do("pull", "stick"); w("up 1"); time.sleep(.3); ok(len(dock()) == 3 and not saved(), "pulled out while its tile is dragged")
    fake.kill(); time.sleep(.5); ok("wmvolume" in subprocess.run(["pgrep", "-af", str(w.bin / "wmvolume")], capture_output=True, text=True).stdout, "goes on when UDisks ends")
    w.quit(); fake = subprocess.Popen([sys.executable, str(ROOT / "tests/fake_disks.py"), str(log)], stdin=subprocess.PIPE, text=True, env=dict(os.environ, HOME=str(d), **env)); time.sleep(.5)
    w = WM(profile="release", home=d, extra=env, size="1280x320"); w.wait(lambda: len(dock()) == 3, what="again"); w(f"exec {w.bin}/wmvolume"); time.sleep(.8); do("plug", "stick"); w.wait(there, what="small"); time.sleep(.3); ok(dock()["wmvolume"][1] == (1216, 256), "it fits exactly at the lower edge")
    do("pull", "stick"); w(f"exec {w.bin}/wmalsamixer"); w.wait(lambda: len(dock()) == 4, what="fourth"); do("plug", "stick"); w.wait(there, what="full"); time.sleep(.3); ok("wmvolume" not in dock() and len(dock()) == 4, "a full dock keeps its tiles, it stays with the icons"); shot("usb8")
    print(n, "passed"); w.quit()
finally: fake.kill(); bus.kill(); shutil.rmtree(d, ignore_errors=True)
