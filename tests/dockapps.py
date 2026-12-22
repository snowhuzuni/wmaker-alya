"""wmgpu, wmdisk, wmtemp, wmtape, wmwalk, wmamp with made-up devices and players. Usage: python3 tests/dockapps.py PICTURE_DIR [parec]
With "parec" pw-record must be unusable, as on Gentoo: bwrap --dev-bind / / --bind /dev/null /usr/bin/pw-cat python3 tests/dockapps.py PICTURE_DIR parec"""
import sys
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
(D / "WindowMaker").write_text("{ WindowPlacement = auto; SaverAfter = 0; }")
def put(p, v): p = home / p; p.parent.mkdir(parents=True, exist_ok=True); p.write_text(str(v))
def load(v): put("drm/card1/device/gpu_busy_percent", v)
load(0); put("drm/card1/device/mem_info_vram_total", 16 << 30); put("drm/card1/device/mem_info_vram_used", int(7.3 * 2**30)); put("drm/card1/device/hwmon/hwmon5/temp1_input", 58000)
for h, d, t in (("hwmon0", "nvme", 41000), ("hwmon2", "k10temp", 47000), ("hwmon3", "asus_wmi_sensors", 216000), ("hwmon4", "amdgpu", 58000)): put(f"hwmon/{h}/name", d); put(f"hwmon/{h}/temp1_input", t)
def io(v): put("proc/diskstats", f" 259 1 {dev} 1 0 {v} 0 1 0 0 0 0 0 0\n 259 2 {dev2} 1 0 0 0 1 0 0 0 0 0 0\n")
src = {l.split()[1]: l.split()[0] for l in open("/proc/mounts") if l.startswith("/dev/")}; other = next(p for p in src if p != "/" and src[p] != src["/"] and not p.startswith(("/boot", "/efi")))
dev, dev2 = (os.path.basename(os.path.realpath(src[p])) for p in ("/", other))
put("proc/mounts", f"{src['/']} / btrfs rw 0 0\n{src[other]} {other} ext4 rw 0 0\nnas:/x /nas nfs rw 0 0\n"); io(0)
# Stands in for pw-record or parec: tones that come and go
REC = (sys.argv[2:] or ["pw-record"])[0]
put(f"bin/{REC}", """#!/usr/bin/env python3
import sys, time, math, random, array
t = 0
while True:
    v = array.array("h", (int(sum(5000 / (1 + i) * (1 + math.sin(t / 24000 * (3 + i))) * math.sin((t + k) * f * 2 * math.pi / 24000) for i, f in enumerate((80, 300, 1100, 3500, 8000)))) for k in range(960)))
    sys.stdout.buffer.write(v.tobytes()); sys.stdout.buffer.flush(); t += 960; time.sleep(.04)
"""); (home / "bin" / REC).chmod(0o755)
w = WM(profile="release", home=home, sizes=(), extra={"PATH": f"{home}/bin:{os.environ['PATH']}"}); log = home / "player"; log.write_text("")
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def tile(a): return next(((1280 - 64, 64 * int(m[1])) for l in w("dump") if (m := re.match(rf"dock (\d+) dockapp.{a} ", l))), None)
def pic(a, name="t"): w(f"shot {OUT}/{name}.png"); x, y = tile(a); return Image.open(OUT / f"{name}.png").convert("RGB").crop((x, y, x + 64, y + 64))
def moves(a, box=(0, 0, 64, 64)): return len({pic(a).crop(box).tobytes() for _ in range(8) if not time.sleep(.17)}) > 2
def keep(a, name): pic(a).resize((384, 384), Image.NEAREST).save(OUT / f"{name}.png")
def popup(): return next((tuple(map(int, m.groups())) for l in w("dump") if (m := re.search(r"^popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))), None)
def click(a, x=30, y=30, b=1): tx, ty = tile(a); w(f"click {tx + x} {ty + y} {b}"); time.sleep(.4)
def menu(a, up=0):
    "right click, then the entry that is this many rows above the last one"
    click(a, b=3); x, y, ww, h = w.wait(popup, what="menu of " + a); time.sleep(.2); w(f"shot {OUT}/menue-{a}.png"); Y = y + h - 10 - up * 23
    w(f"move {x + 20} {Y - 2}"); w(f"click {x + 20} {Y}"); time.sleep(.5); w("move 600 400")
def saved(a): return (D / a).read_text() if (D / a).exists() else ""
def wakes(a, t=4):
    p = pid(a); f = lambda: sum(int(l.split()[1]) for k in os.listdir(f"/proc/{p}/task") for l in open(f"/proc/{p}/task/{k}/status") if l.startswith("voluntary"))
    v = f(); time.sleep(t); return (f() - v) / t
def cpu(a, t=4):
    p = pid(a); f = lambda: sum(map(int, open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[11:13])); v = f(); time.sleep(t); return (f() - v) / t
def pid(name):
    for p in filter(str.isdigit, os.listdir("/proc")):
        try:
            if open(f"/proc/{p}/comm").read().strip() == name and str(home) in open(f"/proc/{p}/environ", errors="replace").read(): return p
        except OSError: pass
time.sleep(5)
for a, o in (("wmgpu", f"--sysfs {home}/drm"), ("wmdisk", f"--proc {home}/proc"), ("wmtemp", f"--sysfs {home}/hwmon"), ("wmtape", ""), ("wmwalk", ""), ("wmamp", "")): w(f"exec {w.bin}/{a} {o}"); w.wait(lambda: tile(a), what=a)
w("move 600 400"); time.sleep(3); w(f"shot {OUT}/ruhe.png")
for a in ("wmgpu", "wmdisk", "wmtemp", "wmtape", "wmwalk", "wmamp"): keep(a, f"{a}-ruhe"); ok(not moves(a), f"{a} rests while nothing happens"); v = wakes(a); ok(v < 5, f"{a} sleeps meanwhile ({v:.1f} wakeups per second)")
# graphics card
load(82); time.sleep(2.5); ok(moves("wmgpu"), "the fan turns under load"); keep("wmgpu", "wmgpu-last"); print("   ", f"wmgpu: {cpu('wmgpu'):.1f} % of one core while turning")
a = pic("wmgpu"); click("wmgpu"); ok(pic("wmgpu").crop((0, 46, 64, 64)).tobytes() != a.crop((0, 46, 64, 64)).tobytes() and "Show = 1" in saved("wmgpu"), "a click shows the temperature"); click("wmgpu"); keep("wmgpu", "wmgpu-speicher")
menu("wmgpu"); ok("Animation = NO" in saved("wmgpu") and not moves("wmgpu"), "the menu stops the fan"); menu("wmgpu"); ok("Animation = YES" in saved("wmgpu") and moves("wmgpu"), "and lets it go on"); load(3); time.sleep(2.5); ok(not moves("wmgpu"), "it stops by itself without load")
# drive
def busy(t=4):
    global pos
    for _ in range(int(t / .25)): pos += 40000; io(pos); time.sleep(.25)
import threading; pos = 0
def during(f): t = threading.Thread(target=busy); t.start(); time.sleep(1.6); r = f(); t.join(); return r
arm = (0, 0, 64, 46)
ok(during(lambda: (moves("wmdisk", arm), keep("wmdisk", "wmdisk-arbeit"))[0]), "the arm moves while the drive works"); time.sleep(2.5); ok(not moves("wmdisk"), "and parks afterwards")
menu("wmdisk"); ok("Animation = NO" in saved("wmdisk") and during(lambda: not moves("wmdisk", arm)), "without animation only the light is on"); time.sleep(2); menu("wmdisk")
click("wmdisk", b=2); ok(f'{other}' in saved("wmdisk"), "the middle button shows the next drive"); menu("wmdisk", 3); ok(re.search(r'Drive = "?/"?;', saved("wmdisk")), "the menu picks one too")
# temperatures
put("hwmon/hwmon2/temp1_input", 82000); time.sleep(3); keep("wmtemp", "wmtemp-warm"); put("hwmon/hwmon2/temp1_input", 104000); time.sleep(3); keep("wmtemp", "wmtemp-heiss"); ok(len({pic("wmtemp").tobytes() for _ in range(12) if not time.sleep(.15)}) == 2, "the lights pulse when it is too hot")
menu("wmtemp"); ok("Animation = NO" in saved("wmtemp") and not moves("wmtemp"), "unless switched off"); menu("wmtemp"); put("hwmon/hwmon2/temp1_input", 47000)
click("wmtemp"); time.sleep(1); ok("Sensor = GPU" in saved("wmtemp"), "a click shows the next sensor"); keep("wmtemp", "wmtemp-gpu")
# music
t = lambda: log.read_text().split("\n")[:-1]
w(f"exec python3 {ROOT}/tests/fake_player.py eins Playing {log} 'Plastic Love und noch viel mehr' 'Mariya Takeuchi'"); w.wait(lambda: t(), what="player"); time.sleep(.8)
keep("wmtape", "wmtape-spielt"); ok(moves("wmtape", (0, 22, 64, 46)), "the reels turn while music plays"); print("   ", f"wmtape: {cpu('wmtape'):.1f} % of one core while playing"); time.sleep(3); keep("wmtape", "wmtape-titel")
click("wmtape", 12, 54); click("wmtape", 52, 54); ok(t()[-2:] == ["eins Previous", "eins Next"], "buttons for the previous and the next title")
menu("wmtape"); ok("Animation = NO" in saved("wmtape") and not moves("wmtape"), "the menu stops reels and text"); keep("wmtape", "wmtape-still"); menu("wmtape"); ok(moves("wmtape"), "and starts them again")
click("wmtape", 32, 54); ok(t()[-1] == "eins PlayPause" and not moves("wmtape"), "pause stops the tape"); keep("wmtape", "wmtape-pause"); click("wmtape", 30, 20); ok(t()[-1] == "eins PlayPause" and moves("wmtape"), "a click on the cassette goes on")
# the same player as a Walkman
keep("wmwalk", "wmwalk-spielt"); ok(moves("wmwalk", (8, 6, 42, 44)), "the Walkman turns too"); print("   ", f"wmwalk: {cpu('wmwalk'):.1f} % of one core while playing")
click("wmwalk", 53, 11); click("wmwalk", 53, 39); ok(t()[-2:] == ["eins Previous", "eins Next"], "its keys for the previous and the next title")
menu("wmwalk"); ok("Animation = NO" in saved("wmwalk") and "Animation = YES" in saved("wmtape") and not moves("wmwalk"), "its menu stops only the Walkman"); menu("wmwalk"); ok(moves("wmwalk"), "and starts it again")
click("wmwalk", 53, 25); ok(t()[-1] == "eins PlayPause" and not moves("wmwalk"), "its orange key is pause"); keep("wmwalk", "wmwalk-pause"); click("wmwalk", 26, 25); ok(t()[-1] == "eins PlayPause" and moves("wmwalk"), "a click on the cassette goes on")
# and in the look of the nineties
B, T = (5, 23, 59, 35), (5, 35, 59, 44); ear = lambda: subprocess.run(["pgrep", "-f", f"{home}/bin/{REC}"], capture_output=True).returncode == 0
click("wmwalk", 53, 25); ok(not moves("wmamp", B) or not moves("wmamp", B), "wmamp: pause stops the bars"); ok(not ear(), "and nobody listens any more"); keep("wmamp", "wmamp-pause")
click("wmamp", 20, 57); ok(t()[-1] == "eins Play" and moves("wmamp", B) and ear(), "its play button: the bars dance at once"); keep("wmamp", "wmamp-spielt"); print("   ", f"wmamp: {cpu('wmamp'):.1f} % of one core while playing"); ok(moves("wmamp", T), "the title runs"); keep("wmamp", "wmamp-titel")
click("wmamp", 30, 28); ok("TimeLeft = YES" in saved("wmamp"), "a click on the display shows the time left"); keep("wmamp", "wmamp-rest"); menu("wmamp", 2); ok("TimeLeft = NO" in saved("wmamp"), "the menu shows the current time"); menu("wmamp", 2); ok("TimeLeft = NO" in saved("wmamp"), "choosing it again changes nothing"); menu("wmamp", 1); ok("TimeLeft = YES" in saved("wmamp"), "and the time left"); menu("wmamp", 2)
menu("wmamp"); ok("Animation = NO" in saved("wmamp") and not moves("wmamp", B) and not moves("wmamp", T) and not ear(), "without animation neither bars nor listening"); a = pic("wmamp").crop((5, 11, 59, 22)).tobytes(); time.sleep(1.5); ok(pic("wmamp").crop((5, 11, 59, 22)).tobytes() != a, "but the time goes on"); menu("wmamp"); ok(moves("wmamp", B), "and back")
click("wmamp", 8, 57); click("wmamp", 56, 57); click("wmamp", 32, 57); click("wmamp", 44, 57); ok(t()[-4:] == ["eins Previous", "eins Next", "eins Pause", "eins Stop"], "previous, next, pause and stop")
subprocess.run(["pkill", "-f", f"fake_player.py eins Playing {log}"]); time.sleep(1); w("move 600 400"); ok(not moves("wmtape"), "the deck is empty once the player is gone"); keep("wmtape", "wmtape-leer"); ok(not moves("wmwalk"), "and so is the Walkman"); keep("wmwalk", "wmwalk-leer"); time.sleep(2); keep("wmamp", "wmamp-leer"); ok(not moves("wmamp") and wakes("wmamp") < 5, "wmamp rests again")
# settings survive a restart
put("GNUstep/Defaults/wmgpu", "{ Animation = NO; Show = 2; }"); os.kill(int(pid("wmgpu")), 15)  # only ours: pkill would also hit the one in the dock of the user
time.sleep(1); load(90); w(f"exec {w.bin}/wmgpu --sysfs {home}/drm"); w.wait(lambda: pid("wmgpu"), what="again"); time.sleep(2); ok(not moves("wmgpu"), "the setting is kept")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "ok")
