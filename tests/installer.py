"""The installer window with a stand-in for sudo and cargo. Nothing is installed. Usage: python3 tests/installer.py PICTURE_DIR"""
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
d = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); src = d / "src"; src.mkdir(); b = d / "bin"; b.mkdir()
for f in ("installer.py", "installer.sh", "installieren.sh"): shutil.copy(ROOT / f, src / f)
def prog(name, text): (b / name).write_text(text); (b / name).chmod(0o755)
prog("sudo", f'''#!/usr/bin/env python3
import getpass, os, sys
ok = "{d}/ok"; log = open("{d}/sudo.log", "a", 1)
if not os.path.exists(ok):
    for i in range(3):
        p = getpass.getpass(os.environ.get("SUDO_PROMPT", "? ")); log.write("pw " + p + "\\n")
        if p == "geheim": break
        print("Sorry, try again.")
    else: sys.exit(1)
log.write(" ".join(sys.argv[1:]) + "\\n"); print("getan")
''')
prog("cargo", f'''#!/bin/sh
[ "$1" = --version ] && echo "cargo 1.99.0" && exit
echo "$@" >> {d}/cargo.log
[ -e {d}/broken ] && echo "error: could not compile wmaker" && exit 101
[ -e {d}/slow ] && n=200 || n=40
for i in $(seq $n); do printf '   Compiling paket%s v1.0\\n' $i; printf '    Building [====>   ] %s/40: wmaker\\r' $i; sleep 0.06; done
''')
prog("pacman", '#!/bin/sh\n[ "$1" = -T ] && echo greetd\nexit 0\n')
w = WM(profile="release", extra={"PATH": f"{b}:/usr/bin"}); time.sleep(.8)
def ok(c, t):
    global n
    if not c: shot("fehler"); print((w.tmp / "log").read_text()[-2500:])
    assert c, t; n += 1; print("ok", t, flush=True)
def shot(name): w(f"shot {OUT}/{name}.png")
def win(): return next((v for v in w.wins().values() if "Alya installieren" in v["title"]), None)
log = lambda: (d / "sudo.log").read_text() if (d / "sudo.log").exists() else ""
w(f"exec sh {src}/installer.sh"); v = w.wait(win, 20, "window"); time.sleep(1.5); i = v["id"]
key = lambda *k: [(w(f"key {x}"), time.sleep(.12)) for x in k]
shot("inst1"); ok(v["w"] > 900, "the window opens")
def nav(back=False): v = win(); w(f"click {v['x'] + v['w'] - (265 if back else 175)} {v['y'] + v['h'] - 28}"); time.sleep(.9)
nav(); shot("inst2"); nav(); time.sleep(1.5); shot("inst3"); ok(not log(), "nothing happens before the button")
nav(); time.sleep(1.5); shot("inst4"); [key(c) for c in "falsch"]; key("Return"); w.wait(lambda: "pw falsch" in log(), 5, "password"); time.sleep(1); shot("inst5"); ok("pacman" not in log(), "a wrong password is asked for again")
[key(c) for c in "geheim"]; key("Return"); w.wait(lambda: "pacman -S --needed --noconfirm" in log(), 5, "packages"); time.sleep(1.2); shot("inst6"); ok(True, "then the packages follow")
w.wait(lambda: "appimage-install.sh" in log(), 12, "install"); ok(log().count("pw geheim") == 3 and log().count("pw ") == 4, "later sudo asks again and gets the same answer"); time.sleep(1); shot("inst7")
c = (d / "cargo.log").read_text(); ok(re.search(r"-j [1-9]", c) and (w.tmp / ".cache/wmaker-alya/threads").read_text().strip() == c.split()[-1], "cargo gets the number of threads, and it is remembered")
l = next(w.tmp.glob(".local/state/*installer.log")).read_text(); ok("geheim" not in l and "Ende: 0" in l and "paket40" in l and "Building [" not in l, "the record has everything but the password")
v = win(); w(f"click {v['x'] + v['w'] - 80} {v['y'] + v['h'] - 38}"); w.wait(lambda: not win(), 5, "closes"); ok(True, "it closes")
(d / "broken").touch(); (d / "ok").touch(); w(f"exec sh {src}/installer.sh"); w.wait(win, 20, "window"); time.sleep(1.5); nav(); nav(); nav(); time.sleep(2.5); shot("inst8"); l = next(w.tmp.glob(".local/state/*installer.log")).read_text(); ok("Ende: 101" in l, "a failed build is reported")
(d / "broken").unlink(); (d / "slow").touch(); v = win(); w(f"click {v['x'] + v['w'] - 110} {v['y'] + v['h'] - 38}"); time.sleep(1.6); v = win(); w(f"click {v['x'] + 330} {v['y'] + v['h'] - 38}"); time.sleep(.8); shot("inst9"); w("click 624 414"); time.sleep(2.5); shot("inst10")
l = next(w.tmp.glob(".local/state/*installer.log")).read_text(); ok("Ende: " in l and "Ende: 0" not in l, "it can be cancelled"); ok(subprocess.run(["pgrep", "-f", str(d / "bin/cargo")], capture_output=True).returncode, "and nothing goes on")

# The cards for the login screen, with made-up /etc folders
(d / "karten.py").write_text(f'''
import os, shutil, sys
sys.path.insert(0, "{src}"); case, etc, init = sys.argv[1:]
import installer as I
I.ETC = etc; isdir, which = os.path.isdir, shutil.which
os.path.isdir = lambda p: init == "systemd" if p == "/run/systemd/system" else isdir(p)
shutil.which = lambda c, *a, **k: "/sbin/rc-update" if c == "rc-update" else which(c, *a, **k)
class A(I.App):
    def do_activate(self):
        i = I.Installer(self); i.present(); i.sidebar.select_row(i.rows["options"]); out = []; active = {{k: c.get_active() for k, c in i.login_cards.items()}}
        for k in ("keep", "alya"):
            c = i.login_cards[k]; c.set_active(True)
            out.append("|".join((c.get_child().get_first_child().get_label(), str(active[k]), i.args()[2], i.how_to_log_in().split()[0])))
        i.login_cards["keep"].set_active(True); open(f"{d}/{{case}}", "w").write("\\n".join(out))
A().run([])
''')
def etc(case, files, link=None):
    r = d / ("etc-" + case); r.mkdir()
    for k, t in files.items(): (r / k).parent.mkdir(parents=True, exist_ok=True); (r / k).write_text(t)
    if link: (r / "lib").mkdir(); (r / "lib" / link).touch(); (r / "systemd/system").mkdir(parents=True); (r / "systemd/system/display-manager.service").symlink_to(r / "lib" / link)
    return r
ours = {"greetd/config.toml": 'command = "/usr/local/bin/alya-wmaker-greetd"'}; rc = lambda n: {"runlevels/default/display-manager": "", "conf.d/display-manager": f'CHECKVT=7\nDISPLAYMANAGER="{n}"\n'}
use = "Anmeldebildschirm von Window Maker Alya verwenden|False|--anmeldung|Neu"
def shut(): v = win(); w(f"click {v['x'] + v['w'] - 23} {v['y'] + 23}")
shut()
for case, init, r, want in (
        ("sddm", "systemd", etc("sddm", {}, "sddm.service"), ["SDDM behalten|True|--ohne-anmeldung|Abmelden", use]),
        ("keiner", "systemd", etc("keiner", ours), ["Keinen einrichten|True|--ohne-anmeldung|An", use]),
        ("alya", "systemd", etc("alya", ours, "greetd.service"), ["Vorherigen Anmeldebildschirm zurückholen|False|--vorherige-anmeldung|Neu", "Anmeldebildschirm von Window Maker Alya behalten|True|--anmeldung|Abmelden"]),
        ("rc-gdm", "OpenRC", etc("rc-gdm", rc("gdm")), ["GDM behalten|True|--ohne-anmeldung|Abmelden", use]),
        ("rc-alya", "OpenRC", etc("rc-alya", rc("greetd") | ours), ["Vorherigen Anmeldebildschirm zurückholen|False|--vorherige-anmeldung|Neu", "Anmeldebildschirm von Window Maker Alya behalten|True|--anmeldung|Abmelden"])):
    w.wait(lambda: not win(), 5, "closed"); w(f"exec python3 -W ignore {d}/karten.py {case} {r} {init}"); w.wait(lambda: (d / case).exists(), 20, case); time.sleep(.6); shot("karten-" + case)
    got = (d / case).read_text().split("\n"); ok(got == want, f"login cards, {case}: {got}"); shut()
w.quit(); shutil.rmtree(d, ignore_errors=True); print(n, "passed")
