"""AppImages in the launcher. Usage: python3 tests/appimage.py PICTURE_DIR FILE.AppImage (one with a window)"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); SRC = pathlib.Path(sys.argv[2]).resolve(); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); (home / "leer").mkdir(); w = WM(profile="release", home=home, extra={"XDG_DATA_DIRS": home / "leer"})
def ok(c, what):
    global n
    assert c, what + "\n" + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
def tool(*a): return subprocess.run([sys.executable, "-B", str(ROOT / "appimage/alya-appimage"), *a], env=w.env, capture_output=True, text=True, stdin=subprocess.DEVNULL)
def line(): return next((l for l in w("dump") if l.startswith("launcher")), "")
w("key Mod4+space"); ok("of 0" in line(), "nothing there yet"); w("key Escape")
r = tool("add", str(SRC)); ok(r.returncode == 0, "added: " + r.stdout + r.stderr); e = next((home / ".local/share/applications").glob("*.desktop")).read_text()
name = re.search(r"^Name=(.*)", e, re.M)[1]; time.sleep(1.5); w("key Mod4+space"); time.sleep(.6); ok(f'["{name}"]' in line(), "the running launcher lists it without a restart"); w(f"shot {OUT}/starter.png")
w("key Return"); w.wait(lambda: w.wins(), 25, "window"); ok(True, "and starts it"); time.sleep(1); w(f"shot {OUT}/fenster.png")
ok(tool("add", str(SRC)).returncode == 1, "twice is refused"); ok(tool("add", "-y", str(SRC)).returncode == 0, "replaced while it runs"); ok(w.wins(), "and it goes on running")
ok(tool("remove", "-y", name).returncode == 0 and not list((home / "Applications").glob("*.AppImage")), "removed"); time.sleep(1.5); w("key Mod4+space"); ok("of 0" in line(), "gone from the launcher")
w.quit(); assert "panicked" not in (home / "log").read_text(); print(n, "passed"); shutil.rmtree(home)
