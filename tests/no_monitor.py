"""All monitors gone, as when the only one is switched off: the session is saved and goes on. Usage: python3 tests/no_monitor.py"""
from wmtest import *
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True); (home / ".zshrc").touch()
(D / "WindowMaker").write_text('{ SaveSessionOnExit = YES; WindowPlacement = auto; }'); w = WM(profile="release", home=home); n = 0
def ok(c, what):
    global n
    assert c, what + "\n" + "\n".join(w("dump")); n += 1; print("ok", what, flush=True)
def app(): return next((v for v in w.wins().values() if v["app"] == "Alacritty"), None)
w("exec alacritty"); w.wait(app, 10, "window"); time.sleep(.6); a = app(); saved = lambda: "Alacritty" in (D / "WMState").read_text().partition("Session")[2] if (D / "WMState").exists() else False
w.wait(saved, 40, "session saved"); ok(True, "the session is saved")
w("unplug WMAKER-1"); ok(not any(l.startswith("screen ") for l in w("dump")), "no monitor is left")
time.sleep(1); w("exec alacritty --class zwei"); w.wait(lambda: any(v["app"] == "zwei" for v in w.wins().values()), 10, "second window"); time.sleep(32); ok(app() and saved(), "a new window meanwhile; the saved session is neither lost nor does saving crash")
w("move 300 300"); w("down"); w("move 400 400"); w("up"); w("dump")
w("plug 1280x800"); time.sleep(1); b = app(); ok((a["x"], a["y"], a["w"], a["h"]) == (b["x"], b["y"], b["w"], b["h"]), "with the monitor the window is back in its place")
w("unplug WMAKER-1"); w.quit(); ok("panicked" not in (home / "log").read_text(), "leaving without a monitor works too"); shutil.rmtree(home, ignore_errors=True); print(n, "passed")
