"""Shift+Alt+F12 opens the main menu, Shift+Alt+F11 the window list; F11 and F12 alone belong to the programs. Usage: python3 tests/menu_key.py"""
import sys
from wmtest import *
n = bad = 0
w = WM(profile="release")
def ok(c, what):
    global n, bad
    n += 1; bad += not c; print("ok" if c else "FEHLER", what, flush=True)
def menu(): return any(l.startswith("menu") for l in w("dump"))
def win(): return next((x for x in w.wins().values() if x["app"] == "probe"), None)
def both(where, keys=("F12", "F11")):
    for k in (m + f for f in keys for m in ("Shift+Mod1+", "Mod1+Shift+")):
        w(f"key {k}"); ok(menu(), f"{k} {where}"); w("key Escape"); ok(not menu(), "closed again")
w("key F12"); w("key F11"); ok(not menu(), "F11 and F12 on the desktop: no menu"); both("on the desktop", ("F12",))  # no windows, no window list
w("exec alacritty --class probe -e sh -c 'cat > getippt'"); w.wait(lambda: win() and win()["w"] > 100, 15, "alacritty"); time.sleep(.8)
w("key F12"); w("key F11"); ok(not menu(), "F11 and F12 in a program: no menu"); both("in a program")
w("key Return"); f = w.tmp / "getippt"; w.wait(lambda: f.exists() and f.read_bytes(), what="typed")
ok(f.read_bytes() == b"\x1b[24~\x1b[23~\n", f"the program gets F12 and F11 once and nothing else {f.read_bytes()!r}")
def title(k): w(f"key {k}"); t = next(l.split(" at ")[0] for l in w("dump") if l.startswith("menu")); w("key Escape"); return t
a, b = title("Mod1+Shift+F12"), title("Mod1+Shift+F11"); ok(a != b, f"two different menus: {a}, {b}")
conf = w.tmp / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True, exist_ok=True)
conf.write_text("{ RootMenuKey = F12; }"); time.sleep(1.5); w("key F12"); ok(menu(), "an own setting still counts"); w("key Escape")
w.quit(); print(n - bad, "von", n); sys.exit(bool(bad))
