"""Dark and light programs, with a dummy gsettings. Usage: python3 tests/dark.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); fake = home / "bin"; fake.mkdir(); calls = home / "calls"; calls.touch(); conf = home / ".config"
(fake / "gsettings").write_text(f"#!/bin/sh\necho \"$@\" >> {calls}\n[ $1 = get ] && echo \"'Breeze-Dark'\"\n"); (fake / "gsettings").chmod(0o755)
g3, g4, kde, own = conf / "gtk-3.0/settings.ini", conf / "gtk-4.0/settings.ini", conf / "kdeglobals", conf / "wmaker-alya/defaults/kdeglobals"
schemes = home / ".local/share/color-schemes"; schemes.mkdir(parents=True)
for a, c in (("Dark", "32,35,38"), ("Light", "239,240,241")): (schemes / f"Probe{a}.colors").write_text(f"[Colors:Window]\nBackgroundNormal={c}\n\n[General]\nName=Probe\n")
for f in (g3, g4): f.parent.mkdir(parents=True)
g3.write_text("[Settings]\ngtk-font-name=Sans 10\n"); g4.write_text("[Settings]\ngtk-font-name=Sans 10\n"); kde.write_text("[General]\nColorScheme=ProbeLight\nfont=F\n")
w = WM(profile="release", size="1280x800", home=home, extra={"PATH": f"{fake}:{os.environ['PATH']}"})
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what; n += 1; print("ok", what, flush=True)
def prefs(): return next((x for x in w.wins().values() if x["app"] == "WPrefs"), None)
def popup(): return next(tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l)))
def choose(i):
    q = prefs(); w(f"click {q['x'] + 440} {q['y'] + 84 + 6 + 164 + 146 + 12}"); time.sleep(.4); x, y, ww, h = popup(); w(f"shot {OUT}/wahl.png"); r = (h - 26) / 3
    w(f"move {x + 20} {y + 30}"); w(f"click {x + 20} {int(y + 25 + r * i + r / 2)}"); time.sleep(.3); q = prefs(); w(f"click {q['x'] + 588} {q['y'] + 497}"); time.sleep(1.8)
time.sleep(1.5); ok(calls.read_text() == "" and not own.exists(), "nothing is touched without being asked")
w(f"exec {w.bin}/wprefs --page appearance"); w.wait(prefs, what="wprefs"); time.sleep(.7); w(f"shot {OUT}/seite.png")
choose(1); c = calls.read_text()
ok("color-scheme prefer-dark" in c and "prefer-dark-theme=true" in g3.read_text() and "Sans 10" in g3.read_text(), "GTK gets dark"); ok("prefer" not in g4.read_text(), "GTK 4 needs no file")
ok("32,35,38" in own.read_text() and "ColorScheme=ProbeDark" in own.read_text(), "KDE programs get the dark sibling"); ok(kde.read_text() == "[General]\nColorScheme=ProbeLight\nfont=F\n", "the user's own file stays without need")
kde.write_text("[General]\nfont=F\n\n[Colors:Window]\nBackgroundNormal=32,35,38\n")
choose(2); ok("prefer-light" in calls.read_text() and "gtk-theme Breeze\n" in calls.read_text() and "prefer-dark-theme=false" in g3.read_text(), "and light again")
ok("239,240,241" in own.read_text() or "Breeze" in own.read_text(), "KDE light"); t = kde.read_text(); ok("32,35,38" not in t and "font=F" in t, "colours that would win are replaced, the rest stays")
choose(0); ok(not own.exists(), "no wish, no own colours")
env = w.tmp / "e"; w(f"exec sh -c 'echo $XDG_CONFIG_DIRS > {env}'"); time.sleep(.5); ok(env.read_text().startswith(str(own.parent) + ":"), "programs look there first")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
