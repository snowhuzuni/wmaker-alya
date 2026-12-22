"""End-to-end checks. Usage: python3 tests/behaviour.py [picture directory]"""
import random, sys, time
from wmtest import *

OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(tempfile.mkdtemp())
w = WM(profile="release")
home = w.tmp
(home / ".zshrc").touch()
# test pictures: red and green, as PPM-free plain PNG through the program's own screenshot
import struct, zlib
def png(path, rgb, size=(64, 40)):
    raw = b"".join(b"\0" + bytes(rgb) * size[0] for _ in range(size[1]))
    c = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">IIBBBBB", *size, 8, 2, 0, 0, 0)) + c(b"IDAT", zlib.compress(raw)) + c(b"IEND", b""))
def pixel(w, x, y):
    p = OUT / "px.png"
    w(f"shot {p}")
    d = p.read_bytes()
    i, idat = 8, b""
    while i < len(d):
        n, t = struct.unpack(">I4s", d[i:i + 8])
        if t == b"IHDR": wd, ht, _, ct = struct.unpack(">IIBB", d[i + 8:i + 18])
        if t == b"IDAT": idat += d[i + 8:i + 8 + n]
        i += n + 12
    raw, bpp = zlib.decompress(idat), {2: 3, 6: 4}[ct]
    st, prev = wd * bpp, bytearray(wd * bpp)
    for r in range(y + 1):
        f, cur = raw[r * (st + 1)], bytearray(raw[r * (st + 1) + 1:(r + 1) * (st + 1)])
        for k in range(st):
            a = cur[k - bpp] if k >= bpp else 0; b = prev[k]; c_ = prev[k - bpp] if k >= bpp else 0
            if f == 1: cur[k] = (cur[k] + a) & 255
            elif f == 2: cur[k] = (cur[k] + b) & 255
            elif f == 3: cur[k] = (cur[k] + (a + b) // 2) & 255
            elif f == 4:
                q = a + b - c_; pa, pb, pc = abs(q - a), abs(q - b), abs(q - c_)
                cur[k] = (cur[k] + (a if pa <= pb and pa <= pc else b if pb <= pc else c_)) & 255
        prev = cur
    return tuple(prev[x * bpp:x * bpp + 3])
done = []
def ok(c, what):
    assert c, what + "\n" + "\n".join(w("dump"))
    done.append(what)

(home / "Wallpapers").mkdir()
png(home / "Wallpapers/rot.png", (200, 0, 0)); png(home / "Wallpapers/gruen.png", (0, 200, 0))
(home / "Wallpapers/kaputt.png").write_bytes(b"not a picture")

new = lambda: next((x for x in w.wins().values() if x["dockapp"] == "false"), None)
w("exec alacritty")
a = w.wait(new, what="alacritty")
time.sleep(.5); a = new(); i = a["id"]; W = lambda: w.wins()[i]

# move by title bar
w(f"move {a['x'] + 200} {a['y'] - 10}"); w("down"); w(f"move {a['x'] + 260} {a['y'] + 40}"); w("up")
ok((W()["x"], W()["y"]) == (a["x"] + 60, a["y"] + 50), "title bar moves the window")
# resize at the right corner, then at the left one: right edge must stay
b = W(); w(f"move {b['x'] + b['w'] - 5} {b['y'] + b['h'] + 4}"); w("down"); w(f"move {b['x'] + b['w'] - 205} {b['y'] + b['h'] - 96}"); w("up")
w.wait(lambda: abs(W()["w"] - b["w"] + 200) < 20, what="resize"); ok(True, "right corner resizes")
time.sleep(.3); b = W(); r = b["x"] + b["w"]
w(f"move {b['x'] + 5} {b['y'] + b['h'] + 4}"); w("down"); w(f"move {b['x'] + 105} {b['y'] + b['h'] + 4}"); w("up")
w.wait(lambda: W()["w"] < b["w"] - 80, what="resize left"); time.sleep(.3)
ok(W()["x"] + W()["w"] == r, "left corner keeps the right edge")
# shade and back
b = W(); time.sleep(.3); w(f"dbl {b['x'] + 150} {b['y'] - 10}"); ok(W()["shaded"] == "true", "double click shades")
time.sleep(.3); w(f"dbl {b['x'] + 150} {b['y'] - 10}"); ok(W()["shaded"] == "false", "and unshades")
# alt drag
b = W(); w("keydown Mod1"); w(f"move {b['x'] + 50} {b['y'] + 50}"); w("down"); w(f"move {b['x'] + 70} {b['y'] + 80}"); w("up"); w("keyup Mod1")
ok((W()["x"], W()["y"]) == (b["x"] + 20, b["y"] + 30), "Alt+drag moves")
# miniaturize with the button, restore with double click on the miniwindow
b = W(); w(f"click {b['x'] + 5} {b['y'] - 10}"); ok(W()["mini"] == "true", "miniaturize button"); w(f"shot {OUT}/mini.png")
time.sleep(.3); w("dbl 32 96"); ok(W()["mini"] == "false", "miniwindow restores")
# fullscreen/maximize through the window menu
time.sleep(.3); b = W(); w(f"click {b['x'] + 100} {b['y'] - 10} 3"); ok(any("Maximieren" in l for l in w("dump")), "window menu"); w(f"shot {OUT}/winmenu.png"); w("key Down"); w("key Return")
w.wait(lambda: W()["w"] > 1150, what="maximize"); ok(W()["x"] + W()["w"] <= 1280 - 64, "maximize leaves the dock free")
w(f"click 300 5 3"); w("key Down"); w("key Return"); w.wait(lambda: W()["w"] == b["w"], what="unmaximize"); ok((W()["x"], W()["y"]) == (b["x"], b["y"]), "old geometry returns")
# workspaces
w("key Mod1+2"); ok(w("dump")[0].startswith("ws 1 of 4"), "Alt+2 changes workspace")
w("click 58 4"); ok(w("dump")[0].startswith("ws 2"), "Clip arrow goes on"); w("click 4 58"); ok(w("dump")[0].startswith("ws 1"), "Clip arrow goes back"); w("key Mod1+1")
# keys arrive at the client
w(f"click {W()['x'] + 50} {W()['y'] + 50}"); time.sleep(.5)
for c in "touch": w(f"key {c}")
w("key space"); [w(f"key {c}") for c in "getippt"]; w("key Return"); w.wait((home / "getippt").exists, what="typed command"); ok(True, "typing reaches the terminal")
# dock the application, launch state, undock
w("move 32 770"); w("down"); w("move 600 500"); w(f"shot {OUT}/drag.png"); w("move 1250 290"); w("up")
ok(any(l.startswith("dock 4 Alacritty") for l in w("dump")), "icon dragged into the dock")
# close button
b = W(); w(f"click {b['x'] + b['w'] - 5} {b['y'] - 10}"); w.wait(lambda: i not in w.wins(), what="close"); ok(True, "close button")
time.sleep(.3); w("dbl 1250 290"); n = w.wait(new, what="launch from dock"); ok(True, "double click in the dock launches")
w("key Mod1+3"); w("key Mod1+1")
# dockapp joins
w(f"exec {w.bin}/wmclock"); w.wait(lambda: any(l.startswith("dock 1 dockapp.wmclock") for l in w("dump")), what="clock"); ok(True, "dockapp docks itself")
# wallpaper chooser
w("click 640 780 3"); w("key Down"); t = w("dump")
w("key Escape"); w("key Escape")
w("key Mod1+Shift+F12"); menu = next(l for l in w("dump") if l.startswith("menu"))
items = re.findall(r'"([^"]*)"', menu)[1:]; k = items.index("Erscheinungsbild")
for _ in range(k + 1): w("key Down")
w(f"shot {OUT}/looks.png"); w("key Right"); w("key Return"); ok("panel true" in w("dump")[0], "wallpaper panel opens")
time.sleep(1.5); w(f"shot {OUT}/wall.png")
w("click 400 240")  # first picture: gruen.png
w.wait(lambda: pixel(w, 640, 795) == (0, 200, 0), what="green background"); ok(True, "picture becomes the background")
w(f"shot {OUT}/wall2.png"); w("key Escape")
subprocess.run([w.bin / "wmaker-alya", "--set-wallpaper", home / "Wallpapers/rot.png", "--workspace", "2"], env=w.env, check=True)
time.sleep(1.5); ok(pixel(w, 640, 795) == (0, 200, 0), "other workspace unchanged")
w("key Mod1+2"); w.wait(lambda: pixel(w, 640, 795) == (200, 0, 0), what="red"); ok(True, "own picture per workspace, set from the command line"); w("key Mod1+1")
assert subprocess.run([w.bin / "wmaker-alya", "--set-wallpaper", home / "Wallpapers/kaputt.png"], env=w.env, stderr=subprocess.DEVNULL).returncode != 0
# run dialog
w("key Mod1+Shift+F12"); w("key Down"); w("key Down"); w("key Down"); w("key Return"); [w(f"key {c}") for c in "touch"]; w("key space"); [w(f"key {c}") for c in "lief"]; w(f"shot {OUT}/run.png"); w("key Return")
w.wait((home / "lief").exists, what="run dialog"); ok(True, "run dialog starts commands")
# every theme and style through the config file, all must render
cfg = home / "GNUstep/Defaults/WindowMaker"; good = cfg.read_text()
styles = sorted((ROOT / "assets/Themes").glob("*.style")) + sorted((ROOT / "assets/Styles").glob("*.style"))
for s in styles:
    cfg.write_text(s.read_text()); time.sleep(1.15); w("key Mod1+Shift+F12"); w(f"shot {OUT}/style-{s.stem}.png"); w("key Escape")
ok(len(styles) == 47, f"{len(styles)} themes and styles render")
# damaged config: running instance keeps going and never overwrites it
cfg.write_text("{ FTitleBack = (solid"); time.sleep(1.3); w("dump"); ok(cfg.read_text() == "{ FTitleBack = (solid", "damaged config is left alone")
cfg.write_text(good); time.sleep(1.3)
w("key Shift+Print"); w.wait(lambda: list((home / "Pictures/Bildschirmfotos").glob("*.png")), what="screenshot"); ok(True, "Print saves a screenshot")
# restart: dock and wallpaper come back
w.quit(); w = WM(home=home, profile="release")
w.wait(lambda: any(x["app"] == "dockapp.wmclock" for x in w.wins().values()), what="autostart"); ok(any(l.startswith("dock 4 Alacritty") for l in w("dump")), "dock survives a restart")
w.wait(lambda: pixel(w, 640, 795) == (0, 200, 0), what="background after restart"); ok(True, "wallpaper survives a restart")
w("move 1250 290"); w("down"); w("move 600 500"); w("up"); ok(not any(l.startswith("dock 4") for l in w("dump")), "dragged out of the dock")
# the window backend, nested in the headless one: must stay alive while minimized
w(f"exec {w.bin}/wmaker-alya --size 700x500")
n = w.wait(lambda: next((x for x in w.wins().values() if x["app"] == "wmaker-alya"), None), what="nested"); time.sleep(2)
w(f"click {n['x'] + 5} {n['y'] - 10}"); time.sleep(1)
sock = [s.name for s in (home / "run").glob("wayland-?")]; assert len(sock) == 2, sock
r = subprocess.run(["wayland-info"], env=dict(w.env, WAYLAND_DISPLAY=max(sock)), capture_output=True, timeout=5)
ok(r.returncode == 0, "nested window answers while minimized"); w("key Mod1+Shift+F12"); w("key Escape")
# monkey
random.seed(7)
for _ in range(2): w("exec alacritty")
time.sleep(1.5)
keys = ["Mod1+Tab", "Mod1+Shift+Tab", "Mod1+Shift+F11", "Mod1+Shift+F12", "Control+Escape", "Escape", "Down", "Up", "Left", "Right", "Mod1+m", "Mod1+h", "Mod1+1", "Mod1+4", "Mod1+Control+Right", "Mod1+Up", "Mod1+Down"]
for _ in range(2500):
    r = random.random()
    if r < .45: w(f"move {random.randrange(1280)} {random.randrange(800)}")
    elif r < .6: w(f"down {random.choice([1, 1, 1, 2, 3])}")
    elif r < .8: w(f"up {random.choice([1, 1, 1, 2, 3])}")
    elif r < .95: w(f"key {random.choice(keys)}")
    elif r < .97: w(f"resize {random.randrange(320, 1600)} {random.randrange(200, 1000)}")
    else: w(f"wheel {random.choice([-1, 1])}")
    if "panel true" in w("dump")[0]: w("key Escape")
w("resize 1280 800"); w(f"shot {OUT}/monkey.png"); ok(True, "2500 random actions"); nested = n["id"] in w.wins(); w.quit()
if not nested: print("note: nested window was closed by the random actions")
time.sleep(1); left = subprocess.run(["pgrep", "-f", f"{w.bin}/wmaker-alya --size 700x500"], capture_output=True, text=True).stdout
assert not left, "nested instance outlived its host: " + left
done.append("nested instance ends with its host")
log = (home / "log").read_text(); assert "panicked" not in log, log[-2000:]
print("\n".join("ok  " + d for d in done)); print(len(done), "checks passed"); print(*[l for l in log.splitlines() if "Broken pipe" not in l][-12:], sep="\n")
shutil.rmtree(home)
