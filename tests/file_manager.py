"""Choosing the file manager in WPrefs, with two made-up ones. Usage: python3 tests/file_manager.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); data = home / "data"; (home / "GNUstep/Defaults").mkdir(parents=True)
for d in ("applications", "dbus-1/services"): (data / d).mkdir(parents=True)
for p in ("alpha", "beta"):
    f = home / p; f.write_text(f'#!/bin/sh\necho "{p} $*" >> {home}/opened\n'); f.chmod(0o755)
    (data / f"applications/org.test.{p}.desktop").write_text(f"[Desktop Entry]\nType=Application\nName={p.title()}\nExec={f} %U\nCategories=System;FileManager;\nMimeType=inode/directory;\n")
    (data / f"dbus-1/services/org.test.{p}.service").write_text(f"[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec={f} --service\n")
(data / "applications/mimeinfo.cache").write_text("[MIME Cache]\ninode/directory=org.test.alpha.desktop;org.test.beta.desktop;\n")
conf = home / ".config"; conf.mkdir(); other = conf / "mimeapps.list"; other.write_text("[Default Applications]\ntext/plain=x.desktop\n")
mine = conf / "windowmaker-mimeapps.list"; svc = home / "run/dbus-1/services/org.freedesktop.FileManager1.service"
w = WM(profile="release", home=home, extra={"XDG_DATA_DIRS": data, "XDG_CURRENT_DESKTOP": "WindowMaker"})
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def opened(cmd):
    (home / "opened").write_text(""); w("exec " + cmd); end = time.time() + 5
    while time.time() < end and not (home / "opened").read_text(): time.sleep(.1)
    return (home / "opened").read_text().strip()
FOLDER = f"xdg-open {home}/data"
SHOW = f"dbus-send --session --print-reply --reply-timeout=1500 --dest=org.freedesktop.FileManager1 /org/freedesktop/FileManager1 org.freedesktop.FileManager1.ShowItems array:string:file://{home}/log string:"
def app(): return next((x for x in w.wins().values() if x["app"] == "WPrefs"), None)
def at(x, y): q = app(); w(f"click {q['x'] + x} {q['y'] + y}"); time.sleep(.3)
ok(opened(FOLDER).startswith("alpha"), "without a choice the first of the system opens folders")
ok(not mine.exists() and not svc.exists(), "and nothing is written")
w(f"exec {w.bin}/wprefs --page expert"); w.wait(app, what="wprefs"); time.sleep(.8)
def choose(keys):
    at(14 + 250, 90 + 68); time.sleep(.3); w(f"shot {OUT}/liste.png")
    q = app(); w(f"click {q['x'] + 200} {q['y'] + 90 + 68 + 50 + keys * 23}"); time.sleep(.3); w(f"shot {OUT}/seite.png"); at(790 - 202, 497); time.sleep(1)
choose(2)
cfg = (home / "GNUstep/Defaults/WindowMaker"); ok("org.test.beta" in cfg.read_text(), "the choice is saved: " + cfg.read_text().strip()[-60:])
ok("inode/directory=org.test.beta.desktop" in mine.read_text() and "beta --service" in svc.read_text(), "association and service are written")
ok(opened(FOLDER).startswith("beta"), "folders open with the chosen one")
ok(opened(SHOW) == "beta --service", "and so does 'show in folder'")
ok(other.read_text() == "[Default Applications]\ntext/plain=x.desktop\n", "the associations of other desktops stay untouched")
choose(0)
ok(not mine.exists() and not svc.exists(), "automatic takes everything back"); ok(opened(FOLDER).startswith("alpha"), "and the system decides again")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "ok")
