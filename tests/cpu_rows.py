"""Does wmcpuwatch show every thread, down to the lower edge? Usage: python3 tests/cpu_rows.py PICTURE_DIR [PROGRAM_DIR]"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); f = home / "stat"; t = 0
def step(busy, k):
    "counters go on; busy: share per thread"
    global t
    t += 1
    for i in range(k): c[i][0] += round(busy(i) * 100); c[i][1] += round((1 - busy(i)) * 100)
    rows = [[sum(x[0] for x in c), sum(x[1] for x in c)]] + c
    tmp = home / "neu"; tmp.write_text("".join(f"cpu{'' if i == 0 else i - 1} {b} 0 0 {d} 0\n" for i, (b, d) in enumerate(rows))); tmp.replace(f)
def ok(x, what):
    global n
    assert x, what
    n += 1; print("ok", what, flush=True)
def shot(name, busy, k):
    for _ in range(12): step(busy, k); time.sleep(.05)
    # between two looks of the dockapp the counters must go on
    import threading; run = [True]
    def go():
        while run[0]: step(busy, k); time.sleep(.05)
    th = threading.Thread(target=go); th.start(); time.sleep(.6)
    p = home / "s.png"; w(f"shot {p}"); run[0] = False; th.join()
    im = Image.open(p).convert("RGB").crop((x, y, x + 64, y + 64)); im.resize((384, 384), 0).save(OUT / f"{name}.png"); return im
for k in (4, 8, 12, 16, 24, 32, 64):
    c = [[0, 0] for _ in range(k)]; step(lambda i: 0, k); w = WM(profile="release", home=home)
    w(f"exec {w.bin}/wmcpuwatch --stat {f}")
    m = w.wait(lambda: next((m for l in w("dump") if (m := re.match(r"dock \S+ dockapp.wmcpuwatch .*pos=Some\(\((\d+), (\d+)\)\)", l))), None), what="wmcpuwatch"); x, y = int(m[1]), int(m[2]); time.sleep(.5)
    full = shot(f"{k}-voll", lambda i: 1, k); idle = shot(f"{k}-leer", lambda i: 0, k); last = shot(f"{k}-letzter", lambda i: i == k - 1, k)
    rows = lambda a: [r for r in range(19, 60) if any(a.getpixel((q, r)) != idle.getpixel((q, r)) for q in range(6, 30))]
    a, b = rows(full), rows(last); print("   ", k, "threads: all", a[0], "-", a[-1], "last one", b)
    ok(b and b[-1] == a[-1] and a == list(range(a[0], a[-1] + 1)), f"{k} threads: the last one is visible at the bottom")
    if k > 4: ok(a[-1] == 57, f"{k} threads: the display is filled to its lower edge, the frame stays")
    shot(f"{k}-treppe", lambda i: (i + 1) / k, k); w.quit()
shutil.rmtree(home, ignore_errors=True); print(n, "ok")
