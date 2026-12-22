"""What games rely on. Usage: python3 tests/games.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
w = WM(profile="release", size="1920x1080"); W = WM(profile="release", size="1280x800")
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png"); print(log()); print(*[l for l in w("dump") if "dockapp=true" not in l], sep="\n")
    assert c, what; n += 1; print("ok", what, flush=True)
cmd = w.tmp / "cmds"; cmd.touch()
def log(): p = pathlib.Path(str(cmd) + ".out"); return p.read_text() if p.exists() else ""
def do(*l, t=.8):
    with cmd.open("a") as f: f.write("\n".join(l) + "\n")
    w.wait(lambda: f"did {l[-1]}\n" in log() or "error" in log(), what=l[-1]); assert "error" not in log(), log(); time.sleep(t)
def win(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def pixel(x, y):
    from PIL import Image
    w(f"shot {OUT}/p.png"); return Image.open(OUT / "p.png").convert("RGB").getpixel((x, y))
def told(): return [l for l in log().splitlines() if l.startswith("size")][-1].split()[1:3]
RED = (0xcc, 0x20, 0x20)
w(f"exec python3 {ROOT}/tests/xgame.py {cmd}"); w.wait(lambda: "ready" in log(), t=15, what="X11 program")
# window without a frame, as large as the monitor, no word about fullscreen
do('make("alt", 1920, 1080); bare(); w.map()', t=1.2); g = win("alt"); ok(g["full"] == "true" and (g["x"], g["y"], g["w"], g["h"]) == (0, 0, 1920, 1080), "a frameless window as large as the monitor is fullscreen")
ok(pixel(1890, 30) == RED, "and covers the dock"); do("w.configure(width=800, height=600)"); g = win("alt"); ok(g["full"] == "false" and (g["w"], g["h"]) == (800, 600), "it can go back to a window"); do("w.configure(width=1920, height=1080)"); ok(win("alt")["full"] == "true", "and to fullscreen again"); do("w.destroy()")
# changes the resolution, then asks for fullscreen
do('make("neu", 1024, 768); w.map()', "mode(1024, 768)", 'state(1, "_NET_WM_STATE_FULLSCREEN")', t=1.5); g = win("neu"); w(f"shot {OUT}/aufloesung.png")
ok(g["full"] == "true" and told() == ["1024", "768"] and (g["w"], g["h"]) == (1920, 1080), "the window gets the size of the pretended resolution"); ok(pixel(1900, 1060) == RED and pixel(960, 540) == RED, "the picture is enlarged to the whole monitor")
w("click 1900 1060"); time.sleep(.4); c = [l for l in log().splitlines() if l.startswith("click")][-1].split(); ok(abs(int(c[1]) - 1900 * 1024 / 1920) < 4 and abs(int(c[2]) - 1060 * 768 / 1080) < 4, "clicks arrive in the same place of the smaller picture")
do("mode(1920, 1080)", t=1.8); g = win("neu"); ok(told() == ["1920", "1080"] and g["w"] == 1920, "back to the real resolution")
do("mode(1280, 720)", t=1.8); g = win("neu"); ok(told() == ["1280", "720"] and pixel(1900, 1060) == RED, "changed while in fullscreen"); do("mode(1920, 1080)", 'state(0, "_NET_WM_STATE_FULLSCREEN")'); g = win("neu"); ok(g["full"] == "false" and g["w"] == 1024, "a window again"); do("w.destroy()")
# past the window manager, with a grabbed keyboard
do('make("sdl1", 1920, 1080, override_redirect=1); w.map(); d.sync(); w.grab_keyboard(True, X.GrabModeAsync, X.GrabModeAsync, X.CurrentTime)', t=1.2); ok(pixel(1890, 30) == RED, "a window past the window manager covers everything"); w("key a"); time.sleep(.4); ok("key 38" in log(), "and gets the keyboard it grabbed"); do("d.ungrab_keyboard(X.CurrentTime); w.destroy()")
# like Steam: a dialog over its window, both without a frame. The X server must know the same order as the screen.
W.wait(lambda: "DISPLAY=:" in (W.tmp / "log").read_text()); cmd2 = W.tmp / "cmds"; cmd2.write_text('make("haupt", 900, 600); bare(); w.map(); h = w\nmake("dialog", 400, 300); bare(); w.set_wm_transient_for(h); w.map()\n')
W(f"exec python3 {ROOT}/tests/xgame.py {cmd2}"); X = lambda: {x["app"]: x for x in W.wins().values()}; W.wait(lambda: "dialog" in X() and "haupt" in X(), 15, "dialog"); time.sleep(.6)
def hits(a, dx, dy): v = X()[a]; W(f"click {v['x'] + dx} {v['y'] + dy}"); time.sleep(.4); return [l for l in pathlib.Path(str(cmd2) + ".out").read_text().splitlines() if l.startswith("click")][-1].split()[-1]
ok(hits("dialog", 200, 150) == "dialog" and hits("haupt", 20, 580) == "haupt" and hits("dialog", 200, 150) == "dialog", "clicks reach the dialog, also after one on its window"); [W(f"close {X()[a]['id']}") for a in ("dialog", "haupt")]
# a game does not stand still out of sight, and Vulkan works
W("exec vkcube --wsi wayland --c 400 && touch fertig"); W.wait(lambda: any("cube" in x["title"].lower() or "cube" in x["app"].lower() for x in W.wins().values()), what="vkcube"); W.wait(lambda: (W.tmp / "fertig").exists(), t=25, what="400 pictures"); ok(True, "Vulkan on Wayland")
w("exec vkcube --wsi xcb --c 400 && touch fertig"); w.wait(lambda: (w.tmp / "fertig").exists(), t=25, what="400 pictures"); ok(True, "Vulkan on X11")
W("exec env WAYLAND_DEBUG=1 vkcube --wsi wayland --c 30 2> proto"); time.sleep(3); t = (W.tmp / "proto").read_text()
for p in ("wp_presentation", "wp_content_type_manager_v1", "wp_pointer_warp_v1", "zwp_linux_dmabuf_v1", "zwp_relative_pointer_manager_v1", "zwp_pointer_constraints_v1"): ok(p in t, p + " is offered")
w.quit(); W.quit(); print(n, "passed")
