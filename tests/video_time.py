"""The clock of wmamp with videos: hours, remaining time, speed, live. Usage: python3 tests/video_time.py PICTURE_DIR"""
import sys
from wmtest import *
from PIL import Image
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
ON = [0b1110111, 0b0100100, 0b1011101, 0b1101101, 0b0101110, 0b1101011, 0b1111011, 0b0100101, 0b1111111, 0b1101111]
PART = [(2, 0), (0, 2), (5, 2), (2, 4), (0, 6), (5, 6), (2, 8)]
def run(name, pos, length, speed, left, secs=0):
    home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
    (D / "wmamp").write_text("{ Animation = NO; TimeLeft = %s; }" % ("YES" if left else "NO"))
    w = WM(profile="release", home=home)
    try:
        w(f"exec python3 {ROOT}/tests/fake_video.py v {pos} {length} {speed}"); time.sleep(1); start = time.time() - 1; w(f"exec {w.bin}/wmamp")
        m = w.wait(lambda: next((m for l in w("dump") if (m := re.match(r"dock \S+ dockapp.wmamp .*pos=Some\(\((\d+), (\d+)\)\)", l))), None), what="wmamp"); time.sleep(1 + secs)
        p = home / "s.png"; w(f"shot {p}"); x, y = int(m[1]), int(m[2]); im = Image.open(p).convert("RGB").crop((x, y, x + 64, y + 64)); im.resize((384, 384), 0).save(OUT / f"{name}.png")
        lit = lambda x, y: im.getpixel((x, y))[1] > 150
        def digit(x): return ON.index(sum(lit(x + dx, 12 + dy) << i for i, (dx, dy) in enumerate(PART)))
        if lit(28, 14) and lit(44, 14): h, mi, s = digit(21) + (10 * digit(14) if lit(15, 12) or lit(19, 14) else 0), digit(30) * 10 + digit(37), digit(46) * 10 + digit(53)
        else: h, mi, s = 0, digit(21) * 10 + digit(29), digit(41) * 10 + digit(49)
        return h * 3600 + mi * 60 + s, time.time() - start
    finally: w.quit(); shutil.rmtree(home, ignore_errors=True)
def ok(c, what):
    global n
    assert c, what
    n += 1; print("ok", what, flush=True)
def near(a, b, by=3): return abs(a - b) <= by
v, t = run("kurz", 754, 1200, 1, False); ok(near(v, 754 + t), f"a short video in minutes and seconds ({v})")
v, t = run("lang", 12147, 12278, 1, False); ok(near(v, 12147 + t), f"over an hour with hours, minutes and seconds ({v})")
v, t = run("rest", 600, 12278, 1, True); ok(near(v, 11678 - t), f"the time left as well ({v})")
v, t = run("zehn", 45296, 86400, 1, True); ok(near(v, 41104 - t), f"more than ten hours ({v})")
v, t = run("schnell", 100, 3000, 2, False, 7); ok(near(v, 100 + 2 * t, 4), f"at double speed it does not fall behind ({v}, {t:.0f} s)")
v, t = run("live", 4000, 1e13, 1, True); ok(near(v, 4000 + t), f"a live broadcast shows the time since its start ({v})")
print(n, "ok")
