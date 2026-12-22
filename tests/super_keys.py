"""Super+Q closes, Super+E opens the file manager, both can be changed in WPrefs. Usage: python3 tests/super_keys.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); data = home / "data"; (data / "applications").mkdir(parents=True)
for p in ("alpha", "beta"):
    f = home / p; f.write_text(f'#!/bin/sh\necho "{p} $*" >> {home}/opened\n'); f.chmod(0o755)
    (data / f"applications/org.test.{p}.desktop").write_text(f"[Desktop Entry]\nType=Application\nName={p.title()}\nExec={f} %U\nCategories=System;FileManager;\nMimeType=inode/directory;\n")
(data / "applications/mimeinfo.cache").write_text("[MIME Cache]\ninode/directory=org.test.alpha.desktop;org.test.beta.desktop;\n")
conf = home / "GNUstep/Defaults/WindowMaker"; conf.parent.mkdir(parents=True)
w = WM(profile="release", home=home, extra={"XDG_DATA_DIRS": data, "XDG_CURRENT_DESKTOP": "WindowMaker"})
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + (conf.read_text() if conf.exists() else "") + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def app(a): return next((x for x in w.wins().values() if x["app"] == a), None)
def opened(key):
    (home / "opened").write_text(""); w("key " + key); end = time.time() + 3
    while time.time() < end and not (home / "opened").read_text(): time.sleep(.1)
    return (home / "opened").read_text().strip()
def term(a, out): w(f"exec alacritty --class {a} -e sh -c 'cat > {home}/{out}'"); w.wait(lambda: app(a), 15, a); time.sleep(.6)
w("key Mod4+q"); time.sleep(.3); ok(True, "without a window nothing happens")
term("eins", "t1"); term("zwei", "t2")
w("key q"); w("key e"); w("key Return"); w.wait(lambda: (home / "t2").read_text(), what="typed"); ok((home / "t2").read_text() == "qe\n", "Q and E alone reach the program")
w("key Mod4+q"); time.sleep(1); ok(app("eins") and not app("zwei"), "Super+Q closes only the focused window")
w("key Mod4+q"); time.sleep(1); ok(not app("eins"), "and then the next one")
ok(opened("Mod4+e") == f"alpha {home}", "Super+E opens the home folder with the program of the system")
# kitty's own entry claims folders, yazi runs in a terminal
def entry(name, cat, more=""):
    f = home / name; f.write_text(f'#!/bin/sh\necho "{name} $*" >> {home}/opened\n'); f.chmod(0o755)
    (data / f"applications/{name}.desktop").write_text(f"[Desktop Entry]\nType=Application\nName=A {name}\nExec={f} %U\nCategories=System;{cat};\nMimeType=inode/directory;\n{more}")
entry("kitty-open", "TerminalEmulator", "NoDisplay=true\n"); entry("yazi", "FileManager", "Terminal=true\n")
def first(a): (data / "applications/mimeinfo.cache").write_text(f"[MIME Cache]\ninode/directory={a}.desktop;org.test.alpha.desktop;org.test.beta.desktop;\n")
first("kitty-open"); time.sleep(6); ok(opened("Mod4+e") == f"alpha {home}", "a terminal that claims folders is not a file manager")
first("yazi"); ok(opened("Mod4+e") == f"alpha {home}", "and one in a terminal comes after those with a window")
first("org.test.beta"); ok(opened("Mod4+e") == f"beta {home}", "but the system may choose among the real ones")
conf.write_text('{ FileManager = "org.test.beta"; }'); time.sleep(1.5); ok(opened("Mod4+e") == f"beta {home}", "or with the chosen one")
# WPrefs: row 7 of the list is the file manager, 8 closing, 9 fullscreen
w(f"exec {w.bin}/wprefs --page shortcuts"); w.wait(lambda: app("WPrefs"), what="wprefs"); time.sleep(.8); w(f"shot {OUT}/kuerzel.png")
def at(x, y): q = app("WPrefs"); w(f"click {q['x'] + x} {q['y'] + y}"); time.sleep(.4)
q = app("WPrefs"); H = q["h"]
def record(row, key): at(200, TOP + row * ROWH + ROWH // 2); at(150, H - 61); w("key " + key); time.sleep(.4); at(588, H - 23); time.sleep(1.2)
src = (pathlib.Path(ROOT) / "crates/wprefs/src/pages.rs").read_text() + (pathlib.Path(ROOT) / "crates/wprefs/src/main.rs").read_text()
TOP = int(re.search(r"const TOP: i32 = (\d+)", src)[1]); ROWH = int(re.search(r"const ROW: i32 = (\d+)", (pathlib.Path(ROOT) / "crates/wings/src/widgets.rs").read_text())[1])
names = re.findall(r'^    \("(\w+Key)", "', src, re.M); R = names.index
record(R("FileManagerKey"), "Mod4+d"); ok(re.search(r'FileManagerKey = "?Mod4\+D', conf.read_text()), "another key recorded for the file manager")
ok(opened("Mod4+d") == f"beta {home}" and opened("Mod4+e") == "", "the new one works, the old one is free")
record(R("FullscreenKey"), "Mod4+g"); ok(re.search(r'FullscreenKey = "?Mod4\+G', conf.read_text()), "another key for fullscreen")
w("key Mod4+g"); time.sleep(.8); ok(app("WPrefs")["full"] == "true", "and it works"); w("key Mod4+g"); time.sleep(.8)
record(R("CloseKey"), "Mod4+d"); t = conf.read_text(); ok(re.search(r'CloseKey = "?Mod4\+D', t) and re.search(r'FileManagerKey = "?None', t), "a key already in use moves to the new action")
w(f"shot {OUT}/geaendert.png"); at(200, TOP + R("CloseKey") * ROWH + ROWH // 2); at(380, H - 61); at(588, H - 23); time.sleep(1.2); ok(re.search(r'CloseKey = "?None', conf.read_text()), "and can be removed")
w("key Mod4+d"); w("key Mod4+q"); time.sleep(.8); ok(app("WPrefs"), "then nothing closes")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
