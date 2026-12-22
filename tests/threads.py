"""How many threads the install script gives to cargo and emerge, with stand-ins for every program. Nothing is installed. Usage: python3 tests/threads.py"""
import os, pathlib, pty, shutil, subprocess, tempfile
ROOT = pathlib.Path(__file__).resolve().parent.parent
d = pathlib.Path(tempfile.mkdtemp(prefix="kerne-")); b = d / "bin"; b.mkdir(); n = 0; log = d / "log"
src = d / "src"; (src / "appimage").mkdir(parents=True); (src / "assets").mkdir(); shutil.copy(ROOT / "installieren.sh", src)
for f in ("install.sh", "appimage/appimage-install.sh"): (src / f).write_text("exit 0\n")
for f in ("alya-wmaker-nvidia-setup", "alya-wmaker-greetd-setup"): (src / "assets" / f).write_text("exit 1\n")
def prog(name, text): (b / name).write_text("#!/bin/sh\n" + text); (b / name).chmod(0o755)
prog("nproc", "echo 8\n"); prog("sudo", '"$@"\n'); prog("pacman", "exit 0\n"); prog("rc-update", "exit 0\n")
prog("cargo", f'[ "$1" = --version ] && echo "cargo 1.99.0" && exit\necho "cargo $*" >> {log}\n')
prog("emerge", f'echo "emerge MAKEOPTS=$MAKEOPTS $*" >> {log}\n')
prog("portageq", '[ "$1" = envvar ] && echo "$FAKE_MAKEOPTS" && exit\nexit 1\n'); prog("tee", "cat >/dev/null\n"); prog("mkdir", 'case "$*" in *portage*) ;; *) exec /usr/bin/mkdir "$@" ;; esac\n')
def run(*a, answer=None, gentoo=False, make="", home="h"):
    log.unlink(missing_ok=True); t = (ROOT / "installieren.sh").read_text()
    if gentoo: t = t.replace("[ ! -r /etc/os-release ] || . /etc/os-release", "ID=gentoo")
    else: a = (*a, "--ohne-pakete")
    # batteries only as the test wants them
    t = t.replace("/sys/class/power_supply", str(d / "strom")); (src / "installieren.sh").write_text(t)
    env = dict(os.environ, HOME=str(d / home), PATH=f"{b}:/usr/bin:/bin", FAKE_MAKEOPTS=make); (d / home).mkdir(exist_ok=True)
    for k in ("XDG_CACHE_HOME", "CARGO_TARGET_DIR"): env.pop(k, None)
    cmd = ["sh", str(src / "installieren.sh"), "--sudo", "--ohne-anmeldung", *a]
    if answer is None: p = subprocess.run(cmd, env=env, stdin=subprocess.DEVNULL, capture_output=True, text=True)
    else:
        m, s = pty.openpty(); os.write(m, answer.encode()); p = subprocess.run(cmd, env=env, stdin=s, capture_output=True, text=True); os.close(m); os.close(s)
    return p, log.read_text() if log.exists() else ""
def ok(c, t, r):
    global n
    assert c, f"{t}\n{r[0].stdout[-1800:]}{r[0].stderr[-800:]}\n{r[1]}"
    n += 1; print("ok", t, flush=True)
r = run(); ok("-j 8" in r[1], "without a battery all threads", r)
r = run("--threads", "3"); ok("-j 3" in r[1], "--threads 3", r)
r = run("-j2"); ok("-j 2" in r[1], "-j2", r)
r = run(); ok("-j 2" in r[1], "the choice is remembered", r)
r = run("--threads=99"); ok("-j 8" in r[1], "never more than there are", r)
for x in ("0", "abc", "-1", ""): r = run("--threads", x); ok(r[0].returncode == 1 and not r[1], f"refuses {x!r}", r)
(d / "strom/BAT0").mkdir(parents=True)
r = run(home="l"); ok("-j 4" in r[1], "a laptop takes half", r)
r = run(answer="\n", home="l2"); ok("von 8 Threads" in r[0].stdout and "[4]" in r[0].stdout and "-j 4" in r[1], "asks, Return takes the suggestion", r)
r = run(answer="x\n2\n", home="l2"); ok("Bitte eine Zahl" in r[0].stdout and "-j 2" in r[1], "asks again after nonsense", r)
r = run("--ja", answer="", home="l2"); ok("Wie viele" not in r[0].stdout and "-j 2" in r[1], "--ja does not ask", r)
r = run("--probe", "--threads", "5", home="l3"); ok("-j 5" in r[0].stdout and not r[1] and not (d / "l3/.cache").exists(), "--probe changes nothing", r)
r = run("--ja", "--threads", "2", gentoo=True, make="-j8 -l8"); ok("emerge MAKEOPTS=-j2 -l2 --jobs=1" in r[1] and "-j 2" in r[1], "emerge is held back too", r)
r = run("--ja", "--threads", "4", gentoo=True, make="-j2"); ok("emerge MAKEOPTS=-j2 -l2" in r[1] and "-j 4" in r[1], "a smaller number in make.conf stays", r)
r = run("--ja", "--threads", "8", gentoo=True, make="-j8"); ok("emerge MAKEOPTS= --" in r[1], "with all threads make.conf decides", r)
shutil.rmtree(d); print(n, "passed")
