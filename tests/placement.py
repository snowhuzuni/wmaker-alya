"""Where new windows open. Usage: python3 tests/placement.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
def ok(c, what):
    global n
    if not c: print(*w("dump"), sep="\n")
    assert c, what; n += 1; print("ok", what, flush=True)
def opened(cmd):
    old = set(w.wins()); w(f"exec {cmd}"); i = w.wait(lambda: next((i for i, v in w.wins().items() if i not in old and v["dockapp"] == "false"), None), 20, cmd); time.sleep(1); return w.wins()[i]
# the middle of the space beside the dock; the frame adds a title bar of about 20 pixels
off = lambda v: (v["x"] + v["w"] / 2 - (1280 - 64) / 2, v["y"] + v["h"] / 2 - 400)
mid = lambda v: abs(off(v)[0]) <= 24 and abs(off(v)[1]) <= 24
PROMPTS = {"zenity": "zenity --password", "kdialog": "kdialog --password Passwort", "ksshaskpass": "ksshaskpass Passwort", "pinentry-qt": "sh -c '(echo GETPIN; sleep 60) | pinentry-qt'"}
have = {k: c for k, c in PROMPTS.items() if shutil.which(k)}
for conf in ("", "WindowPlacement = auto;", "WindowPlacement = cascade;"):
    w = WM(profile="release"); d = w.tmp / "GNUstep/Defaults"; w.quit(); d.mkdir(parents=True, exist_ok=True); (d / "WindowMaker").write_text("{" + conf + "}"); w = WM(profile="release", home=w.tmp); name = conf or "default"
    a = opened("alacritty"); b = opened("alacritty")
    if not conf:
        ok(mid(a), "a window opens in the middle"); ok(b["x"] - a["x"] == 24 and b["y"] - a["y"] == 24, "the next one a little beside it")
    else: ok(not mid(a), f"{name}: other settings still count")
    for k, c in have.items():
        v = opened(c); w(f"shot {OUT}/{k}-{name.split()[-1].strip(';')}.png"); ok(mid(v), f"{name}: {k} in the middle, off by {off(v)}, app {v['app']}"); w(f"close {v['id']}"); time.sleep(.4)
    w.quit()
print(n, "passed")
