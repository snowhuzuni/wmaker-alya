"""The chosen terminal reaches programs as $TERMINAL, and Luciole opens it. As on Gentoo, without xdg-terminal-exec:
bwrap --dev-bind / / --bind /dev/null /usr/bin/xdg-terminal-exec python3 tests/terminal_env.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); (home / "GNUstep/Defaults").mkdir(parents=True); (home / "bin").mkdir(); conf = home / "GNUstep/Defaults/WindowMaker"
for t in ("foot", "ghostty", "mine"): f = home / "bin" / t; f.write_text(f'#!/bin/sh\necho "{t} $PWD $*" >> {home}/opened\n'); f.chmod(0o755)
def choose(t): conf.write_text(f'{{ WindowPlacement = auto; SaverAfter = 0; Terminal = "{t}"; }}')
choose(f"{home}//bin/ghostty")
w = WM(profile="release", home=home, extra={"PATH": f"{home}/bin:{os.environ['PATH']}", "TERMINAL": "mine"})
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def env():
    f = home / "env"; f.unlink(missing_ok=True); w(f"exec printenv TERMINAL > {f}.x; mv {f}.x {f}"); w.wait(f.exists, what="env"); return f.read_text().strip()
ok(env() == f"{home}//bin/ghostty", "the choice is in $TERMINAL")
if shutil.which("luciole"):
    def luc(): return next((x for x in w.wins().values() if "luciole" in x["app"].lower()), None)
    def opens(pre):
        (home / "opened").write_text(""); (home / "leer").mkdir(exist_ok=True); w(f"exec {pre} luciole {home}/leer"); q = w.wait(luc, 15, "luciole"); time.sleep(2)
        w(f"click {q['x'] + q['w'] // 2} {q['y'] + q['h'] * 2 // 3}"); w("key F4"); time.sleep(1.5); w(f"shot {OUT}/luciole.png"); t = (home / "opened").read_text().strip(); print("   ", t)
        w(f"exec kill $(cat {home}/pid)"); w.wait(lambda: not luc(), what="luciole ends"); return t
    run = f"sh -c 'echo $$ > {home}/pid; exec \"$@\"' x"
    ok(opens(f"{run} env -u TERMINAL").startswith("foot"), "without the variable Luciole picks foot")
    ok(opens(run).startswith(f"ghostty {home}/leer"), "with it Luciole opens the chosen one, in its folder")
choose("foot"); time.sleep(1.5); ok(env() == "foot", "a new choice counts at once")
choose("gibtsnicht"); time.sleep(1.5); ok(env() == "ghostty", "a missing one falls back to one that is there")
choose(""); time.sleep(1.5); ok(env() == "mine", "automatic keeps the one of the user's own environment")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "ok")
