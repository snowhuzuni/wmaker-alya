"""Endurance run: random use in an invisible session, looking for crashes and growing memory.
Usage: python3 tests/dauerlauf.py PICTURE_DIR [SECONDS] [SEED]
It cannot reach the computer around it: no system bus, harmless stand-ins for systemctl and the like. Nothing is typed
while the screen is locked, since wrong passwords count against the real account."""
import random, signal
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); secs = float(sys.argv[2]) if len(sys.argv) > 2 else 300; seed = int(sys.argv[3]) if len(sys.argv) > 3 else 1
R = random.Random(seed); home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True); (home / ".zshrc").touch()
fake = home / "bin"; fake.mkdir()
for n in ("systemctl", "loginctl", "shutdown", "poweroff", "reboot", "halt", "sudo", "doas", "pkexec", "busctl"): (fake / n).write_text("#!/bin/sh\nexit 0\n"); (fake / n).chmod(0o755)
C = D / "WindowMaker"; CONFS = ["{}", '{ WindowPlacement = auto; FocusMode = sloppy; }', '{ DisableClip = YES; IconPosition = trv; }', '{ WindowSnapping = YES; HotCorners = YES; IconPosition = brh; }', '{ DisableDock = YES; DisableMiniwindows = YES; }', '{ kaputt = (((; }']
C.write_text(CONFS[1]); (D / "WMState").write_text('{ Clip = { Position = "0,-64"; }; }')
w = WM(profile="release", home=home, extra={"DBUS_SYSTEM_BUS_ADDRESS": "unix:path=/nonexistent", "PATH": f"{fake}:{os.environ['PATH']}"})
def pid():
    for p in pathlib.Path("/proc").glob("[0-9]*"):
        try:
            if (p / "cmdline").read_bytes().startswith(str(w.bin / "wmaker-alya").encode()) and f"HOME={home}\0".encode() in (p / "environ").read_bytes(): return int(p.name)
        except OSError: pass
PID = pid()
def mem():
    s = pathlib.Path(f"/proc/{PID}/smaps_rollup").read_text(); return int(re.search(r"Pss_Anon:\s+(\d+)", s)[1]) / 1024, len(os.listdir(f"/proc/{PID}/fd"))
styles = sorted([*(ROOT / "assets/Themes").glob("*.style"), *(ROOT / "assets/Styles").glob("*.style")]); DOCK = ["wmclock", "wmram", "wmcpuwatch", "wmsystemtray", "wmtape"]
def free(): w("key Escape"); w("key Escape"); w("key Escape")
def quiet(): return w("dump")[0].split("panel ")[1].startswith("false menus 0")
def spot(): return R.randint(-20, 2300), R.randint(-20, 900)
def drag():
    (x, y), (a, b) = spot(), spot(); w(f"move {x} {y}"); b1 = R.choice([1, 1, 1, 3]); w(f"down {b1}")
    for k in range(1, 5): w(f"move {x + (a - x) * k // 4} {y + (b - y) * k // 4}")
    w(f"up {b1}"); free()
def program():
    if len(w.wins()) < 9: w("exec " + R.choice(["alacritty", "alacritty --class zwei", "alacritty --class drei -e sh -c 'exit 0'", f"python3 {ROOT}/tests/xapp.py", f"{w.bin}/wprefs --page {R.choice(['dock', 'fonts', 'saver', 'screens'])}", f"{w.bin}/{R.choice(DOCK)}"]))
def close():
    v = list(w.wins()); v and w(f"close {R.choice(v)}")
def act():
    v = list(w.wins()); v and w(f"activate {R.choice(v)}")
def menu():
    x, y = spot(); w(f"click {x} {y} 3")
    for _ in range(R.randint(0, 9)): w("key " + R.choice(["Down", "Up", "Right", "Left"]))
    w(f"move {x + R.randint(0, 200)} {y + R.randint(0, 300)}"); w("wheel 1"); free()
def panel():
    w("key " + R.choice(["Mod4+space", "Mod4+x", "Mod1+Tab"])); [w(f"key {c}") for c in R.choice(["ala", "zz", "", "w"])]; w("wheel 2"); free()
def monitor():
    s = re.findall(r"screen (\S+) ", "\n".join(w("dump")))
    if len(s) > 1 and R.random() < .6 or len(s) > 2: w(f"unplug {R.choice(s)}")
    else: w("plug " + R.choice(["1920x1080", "1280x800", "2560x1440@1.5", "640x480", "3840x2160@2"]))
def keys(): w("key " + R.choice(["Mod1+m", "Mod4+f", "Mod4+m", "Mod1+1", "Mod1+2", "Mod1+3", "Mod1+h", "Mod4+s", "Mod1+Tab", "F5", "a", "Mod1+Shift+F12", "Mod1+Shift+F11"])); R.random() < .7 and free()
def theme(): w(f"theme {R.choice(styles)}")
def conf(): C.write_text(R.choice(CONFS))
def note(): w(f"exec notify-send -t {R.choice([300, 3000])} 'Titel {R.random()}' '{'Text ' * R.randint(0, 80)}'")
def kill():
    "a program that just vanishes"
    for p in pathlib.Path("/proc").glob("[0-9]*"):
        try:
            if b"alacritty" in (p / "cmdline").read_bytes() and f"HOME={home}\0".encode() in (p / "environ").read_bytes(): return os.kill(int(p.name), signal.SIGKILL)
        except OSError: pass
def click():
    if quiet(): x, y = spot(); w(f"{R.choice(['click', 'click', 'dbl'])} {x} {y} 1"); free()
def shot(): w("key Print"); drag()
JOBS = [(program, 6), (close, 5), (act, 8), (menu, 8), (panel, 4), (monitor, 2), (keys, 12), (theme, 1), (conf, 1), (note, 3), (kill, 1), (click, 14), (drag, 12), (shot, 1)]
def calm():
    "the same state each time, to compare the memory"
    free(); C.write_text(CONFS[1]); end = time.time() + 12
    while time.time() < end and (v := w.wins()): [w(f"close {i}") for i in v]; time.sleep(.3)
    s = re.findall(r"screen (\S+) ", "\n".join(w("dump")))
    if not s: w("plug 1280x800")
    for o in s[1:]: w(f"unplug {o}")
    w(f"theme {styles[0]}"); time.sleep(3)
start = last = time.time(); seen, n, done = [], 0, []
try:
    while time.time() - start < secs:
        f = R.choices([j[0] for j in JOBS], [j[1] for j in JOBS])[0]; done = done[-30:] + [f.__name__]; f(); n += 1; time.sleep(R.choice([0, 0, .01, .05]))
        if time.time() - last > 45:
            calm(); m, fd = mem(); seen.append((m, fd)); print(f"{time.time() - start:5.0f} s  {n:6} Schritte  {m:6.1f} MB  {fd} Dateien", flush=True); last = time.time()
    calm(); m, fd = mem(); seen.append((m, fd)); print(f"Ende {n} Schritte  {m:.1f} MB  {fd} Dateien", flush=True)
    # The lock: monitors come and go, the locker dies. The screen stays locked all the time.
    state = lambda: next(l for l in w("dump") if l.startswith("lock")); w("plug 1920x1080"); w("lock"); w.wait(lambda: state().startswith("lock true surfaces 2"), 10, "locked")
    for k in range(25):
        s = re.findall(r"screen (\S+) ", "\n".join(w("dump")))
        if k % 5 == 4:
            for o in s: w(f"unplug {o}")
            assert state().startswith("lock true"); w("plug 1280x800")
        elif k % 5 == 2:
            for p in pathlib.Path("/proc").glob("[0-9]*"):
                try:
                    if (p / "cmdline").read_bytes().startswith(str(w.bin / "wmlock").encode()) and f"HOME={home}\0".encode() in (p / "environ").read_bytes(): os.kill(int(p.name), signal.SIGKILL)
                except OSError: pass
        else: w("plug 1024x768" if len(s) < 3 else f"unplug {R.choice(s)}")
        assert state().startswith("lock true"), "the screen opened by itself"
    w.wait(lambda: f"surfaces {len(re.findall(r'screen WM', chr(10).join(w('dump'))))}" in state(), 12, "every monitor is covered again"); w(f"shot {OUT}/sperre-{seed}.png"); print("ok Sperre")
except BaseException: print("zuletzt:", done, "\n", (home / "log").read_text()[-6000:]); raise
w.quit(); log = (home / "log").read_text(); (OUT / f"log-{seed}.txt").write_text(log); assert "panicked" not in log, log[log.index("panicked") - 300:][:3000]
half = seen[len(seen) // 2:]; print(f"Startwert {seed}: {seen[0][0]:.0f} -> {seen[-1][0]:.0f} MB, zweite Hälfte {half[-1][0] - half[0][0]:+.1f} MB, Dateien {seen[0][1]} -> {seen[-1][1]}; Log {len(log) // 1024} KB"); shutil.rmtree(home, ignore_errors=True)
