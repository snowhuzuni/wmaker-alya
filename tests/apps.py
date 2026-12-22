"""Starts installed programs one after the other in an isolated home and reports which open a window.
Usage: python3 tests/apps.py PICTURE_DIRECTORY "name | command | terminal" ... (or a file with such lines)"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True)
SKIP = re.compile(r"btrfs|limine|DiskUtility|partition|KernelManager|scx-|printer|hplip|uiscan|shelly|cachyos-|arch-update|steam|Teardown|jdownloader|kdeconnect|cups|kwallet|swmm|totk|senjou|nxtool|kdesystemsettings|jconsole-java17|jshell|vim|bssh|bvnc")
lines = pathlib.Path(sys.argv[2]).read_text().splitlines()
w = WM(profile="release", size="1600x1000"); time.sleep(2); bad = []; good = 0
(w.tmp / ".zshrc").touch()
for l in lines:
    name, cmd, term = [p.strip() for p in l.split("|")]
    if SKIP.search(name): continue
    cmd = re.sub(r" %[a-zA-Z]", "", cmd)
    if term == "true": cmd = "alacritty -e " + cmd
    old = set(w.wins()); w("exec " + cmd); t = time.time(); n = []
    while time.time() - t < 25 and not n:
        n = [x for i, x in w.wins().items() if i not in old]; time.sleep(.3)
    took = round(time.time() - t, 1); time.sleep(3)
    n = [x for i, x in w.wins().items() if i not in old]
    print("ok    " if n else "NICHTS", name, took, [(x["app"], x["title"][:40], f'{x["w"]}x{x["h"]}', "X11" if x["x11"] == "true" else "") for x in n], flush=True)
    w(f"shot {OUT}/{name}.png"); good += bool(n)
    if not n: bad.append(name)
    for _ in range(3):
        for i in w.wins():
            if i not in old: w(f"close {i}")
        time.sleep(.7)
print(good, "ok, ohne Fenster:", bad); w.quit(); print("log:", w.tmp / "log")
