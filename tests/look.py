"""Fonts, the default terminal and what goes to the login screen.
Usage: python3 tests/look.py PICTURE_DIR DIRECTORY_WITH_IOSEVKA_NERD_FONT"""
import pwd, sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); base = home / "greetd"; look = base / "looks" / pwd.getpwuid(os.getuid()).pw_name; look.mkdir(parents=True)
fonts = home / ".local/share/fonts"; fonts.mkdir(parents=True)
for f in pathlib.Path(sys.argv[2]).rglob("IosevkaNerdFont-*.ttf"): shutil.copy(f, fonts)
cur = home / ".local/share/icons/Meins/cursors"; cur.mkdir(parents=True); (cur.parent / "index.theme").write_text("[Icon Theme]\nName=Meins\nInherits=Adwaita\n")
src = next(p for p in pathlib.Path("/usr/share/icons").glob("*/cursors/left_ptr") if p.is_file()); shutil.copy(src, cur / "left_ptr"); (cur / "default").symlink_to("left_ptr"); (cur / "boese").symlink_to("/etc/passwd")
fake = home / "bin"; fake.mkdir()
for t in ("ghostty", "alacritty"): (fake / t).write_text(f'#!/bin/sh\necho {t} "$@" >> {home}/term\n'); (fake / t).chmod(0o755)
apps = home / ".local/share/applications"; apps.mkdir()
(apps / "g.desktop").write_text("[Desktop Entry]\nType=Application\nName=Ghostty\nExec=ghostty --gtk-single-instance=true\nCategories=System;TerminalEmulator;\n")
(apps / "top.desktop").write_text("[Desktop Entry]\nType=Application\nName=AAAtop\nExec=top -d 3\nTerminal=true\nCategories=Game;\n")
w = WM(profile="release", size="1280x800", home=home, extra={"ALYA_GREETD_DIR": base, "XCURSOR_THEME": "Meins", "XCURSOR_SIZE": 32, "PATH": f"{fake}:{os.environ['PATH']}"})
conf = home / "GNUstep/Defaults/WindowMaker"
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + (conf.read_text() if conf.exists() else "")
    n += 1; print("ok", what, flush=True)
def app(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def text(): return conf.read_text() if conf.exists() else ""
def popup(): return next(tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l)))
def prefs(page): w(f"exec {w.bin}/wprefs --page {page}"); w.wait(lambda: app("WPrefs"), what="wprefs"); time.sleep(1)
def at(x, y): q = app("WPrefs"); w(f"click {q['x'] + x} {q['y'] + y}"); time.sleep(.2)
def typ(s):
    for c in s: w("key " + {" ": "space"}.get(c, c))
    time.sleep(.3)
SAVE, CLOSE = (588, 497), (716, 497)
def close(): at(*CLOSE); w.wait(lambda: not app("WPrefs"), what="closed")
L = look / "Defaults/WindowMaker"
w.wait(lambda: L.exists() and (look / "cursor").exists(), what="first transfer"); time.sleep(.5)
ok((look / "cursor").read_text() == "32 Meins\n" and (look / "icons/Meins/cursors/default").is_symlink(), "a pointer theme of the user goes along")
ok(not (look / "icons/Meins/cursors/boese").is_symlink() and not list((look / "fonts").iterdir()), "no links to elsewhere, no fonts that are not used")
# one font for everything
prefs("fonts"); at(480, 102); typ("iosevka ner"); w(f"shot {OUT}/suche.png"); at(460, 90 + 30 + 10); w(f"shot {OUT}/gewaehlt.png"); at(*SAVE); time.sleep(1.5)
t = text(); ok(t.count('"Iosevka Nerd Font') == 7, "one click changes all fonts"); ok("LargeDisplayFont" in t and re.search(r'WindowTitleFont = "Iosevka Nerd Font:bold:pixelsize=\d+"', t), "sizes and weights stay"); w(f"shot {OUT}/iosevka.png")
w.wait(lambda: len(list((look / "fonts").iterdir())) == 2, what="fonts at the login screen"); ok("Iosevka Nerd Font" in L.read_text(), "the login screen gets the font and its files, without the light one")
# a single one: menu text in 16
at(60, 90 + 22 + 1 + 3 * 18 + 8); at(100, 90 + 270); x, y, ww, h = popup(); w(f"shot {OUT}/groesse.png"); r = (h - 2 - 24) / 16; w(f"move {x + 20} {y + 40}"); w(f"click {x + 20} {int(y + 25 + r * 8 + r / 2)}"); time.sleep(.3); at(*SAVE); time.sleep(1.3)
ok('MenuTextFont = "Iosevka Nerd Font:pixelsize=16"' in text() and text().count("pixelsize=16") == 1, "one font alone"); close()
w("click 1000 790 3"); time.sleep(.3); ok(any(l.startswith("menu ") for l in w("dump")), "a menu at the edge stays open"); w(f"shot {OUT}/menue.png"); w("key Escape")
# terminal
w("key Mod4+Return"); time.sleep(.5); ok((home / "term").read_text() == "ghostty\n", "the shortcut opens a terminal")
prefs("expert"); w(f"shot {OUT}/terminal.png"); at(200, 90 + 68); w("key BackSpace"); typ("alacritty"); w("key Return"); at(*SAVE); time.sleep(1.3); ok("Terminal = alacritty" in text(), "another one is saved"); w(f"shot {OUT}/terminal2.png")
w("key Mod4+Return"); time.sleep(.5); ok((home / "term").read_text().split() == ["ghostty", "alacritty"], "and used at once")
at(200, 90 + 36); x, y, ww, h = popup(); w(f"shot {OUT}/terminalwahl.png"); w("key Escape"); close()
# login screen page
prefs("login"); w(f"shot {OUT}/anmeldung.png"); before = L.read_text()
at(40, 90 + 34); at(40, 90 + 126); at(*SAVE); time.sleep(1.5); ok("GreeterSync = NO" in text() and L.read_text() == before, "switched off, nothing is transferred")
at(680, 90 + 317); time.sleep(1.8); ok("WorkspaceBack" not in L.read_text() and L.read_text() != before, "the button transfers once, without the wallpaper"); w(f"shot {OUT}/anmeldung2.png"); close()
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
