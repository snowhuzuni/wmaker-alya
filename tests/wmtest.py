"""Drives wmaker-alya --headless in an isolated home directory."""
import os, pathlib, re, shutil, subprocess, sys, tempfile, time

ROOT = pathlib.Path(__file__).resolve().parent.parent

class WM:
    def __init__(self, size="1280x800", profile="debug", home=None, lang="de_DE.UTF-8", sizes=(), args=(), extra={}):
        self.tmp = pathlib.Path(home or tempfile.mkdtemp(prefix="wmtest-"))
        run = self.tmp / "run"
        run.mkdir(mode=0o700, exist_ok=True)
        env = dict(os.environ, HOME=str(self.tmp), XDG_RUNTIME_DIR=str(run), LANG=lang, LC_ALL=lang, RUST_BACKTRACE="1")
        for k in ("WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "WMAKER_USER_ROOT", "LC_MESSAGES", "XAUTHORITY"):
            env.pop(k, None)
        env.update({k: str(v) for k, v in extra.items()})
        self.env = env
        self.bin = ROOT / "target" / profile
        self.log = open(self.tmp / "log", "a")
        self.p = subprocess.Popen(["dbus-run-session", "--", str(self.bin / "wmaker-alya"), "--headless", "--size", size, *(a for s in sizes for a in ("--size", s)), *args],
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.log, text=True, env=env, cwd=self.tmp)
        self("dump")

    def __call__(self, cmd):
        self.p.stdin.write(cmd + "\n")
        self.p.stdin.flush()
        out = []
        while True:
            l = self.p.stdout.readline()
            if not l:
                raise SystemExit("wmaker died:\n" + (self.tmp / "log").read_text()[-3000:])
            if l.startswith("error:"):
                raise AssertionError(f"{cmd}: {l.strip()}")
            if l == "ok\n":
                return out
            out.append(l.rstrip("\n"))

    def wins(self):
        r = {}
        for l in self("dump"):
            m = re.match(r'win (\d+) app=(\S*) title="(.*)" at (-?\d+),(-?\d+) (\d+)x(\d+) (.*)', l)
            if m:
                d = dict(k.split("=") for k in m[8].split())
                d.update(id=int(m[1]), app=m[2], title=m[3], x=int(m[4]), y=int(m[5]), w=int(m[6]), h=int(m[7]))
                r[d["id"]] = d
        return r

    def wait(self, f, t=8, what=""):
        end = time.time() + t
        while time.time() < end:
            v = f()
            if v:
                return v
            time.sleep(0.05)
        raise AssertionError(f"timeout: {what}\n" + "\n".join(self("dump")) + "\n" + (self.tmp / "log").read_text()[-2000:])

    def quit(self):
        try:
            self("quit")
        except SystemExit:
            pass
        self.p.wait(10)
