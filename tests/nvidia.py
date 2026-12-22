"""alya-wmaker-nvidia-setup on a made-up computer, as no NVIDIA card is at hand. Needs bwrap. Usage: python3 tests/nvidia.py"""
import json, pathlib, shutil, subprocess, tempfile
ROOT = pathlib.Path(__file__).resolve().parent.parent; n = 0
P, M = "nvidia/nvidia-application-profiles-rc.d/50-wmaker-alya", "modprobe.d/wmaker-alya-nvidia.conf"
def ok(c, what):
    global n
    assert c, what; n += 1; print("ok", what, flush=True)
class PC:
    def __init__(s, vendor="0x10de", driver="nvidia", modeset="Y", fbdev=True, params="PreserveVideoMemoryAllocations: 0\nUseKernelSuspendNotifiers: 0\n", systemd=True, sleep=True, cmdline="quiet"):
        s.t = t = pathlib.Path(tempfile.mkdtemp()); s.systemd = systemd; s.etc = t / "etc"
        def f(p, c=""): (t / p).parent.mkdir(parents=True, exist_ok=True); (t / p).write_text(c); return t / p
        for d in ("etc", "var/lib", "run", "proc", "sys/module", "units", "elogind", "bin"): (t / d).mkdir(parents=True)
        f("sys/bus/pci/devices/0/vendor", "0x1022\n"); f("sys/bus/pci/devices/0/class", "0x060000\n"); f("sys/bus/pci/devices/1/vendor", vendor + "\n"); f("sys/bus/pci/devices/1/class", "0x030000\n"); f("proc/cmdline", cmdline)
        if driver == "nvidia":
            f("proc/driver/nvidia/version"); f("proc/driver/nvidia/params", params); f("sys/module/nvidia_drm/parameters/modeset", modeset + "\n")
            if fbdev: f("sys/module/nvidia_drm/parameters/fbdev", "N\n")
        if driver == "nouveau": (t / "sys/module/nouveau").mkdir()
        if systemd: (t / "run/systemd/system").mkdir(parents=True)
        if sleep and systemd: [f(f"units/nvidia-{u}.service") for u in ("suspend", "hibernate", "resume")]
        if sleep and not systemd: f("elogind/nvidia").chmod(0o755)
        f("on"); f("bin/systemctl", '#!/bin/sh\ncase "$1" in\nis-enabled) grep -qx "$3" /on ;;\nenable) shift; printf "%s\\n" "$@" >> /on ;;\ndisable) shift; for d; do sed "/^$d\\$/d" /on > /tmp/o; cat /tmp/o > /on; done ;;\nesac\n').chmod(0o755)
    def __call__(s, *a, uid="0"):
        b = ["bwrap", "--unshare-user", "--uid", uid, "--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib64", "--symlink", "usr/lib", "/lib", "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", str(ROOT / "assets"), "/a", "--tmpfs", "/usr/lib/systemd/system", "--ro-bind", str(s.t / "units"), "/usr/lib/systemd/system"]
        if not s.systemd: b += ["--ro-bind", str(s.t / "elogind"), "/etc2"]
        for d in ("etc", "var", "run", "proc", "sys", "on", "bin"): b += ["--bind", str(s.t / d), {"bin": "/b"}.get(d, "/" + d)]
        if not s.systemd: (s.etc / "elogind/system-sleep").mkdir(parents=True, exist_ok=True); [shutil.copy(x, s.etc / "elogind/system-sleep") for x in (s.t / "elogind").iterdir()]
        p = subprocess.run([*b, "--setenv", "PATH", "/b:/usr/bin", "/usr/bin/sh", "/a/alya-wmaker-nvidia-setup", *a], capture_output=True, text=True); s.out = p.stdout + p.stderr; return p.returncode
    def read(s, f): return (s.etc / f).read_text() if (s.etc / f).exists() else None
    def files(s): return sorted(str(p.relative_to(s.etc)) for p in s.etc.rglob("*") if p.is_file() and "elogind" not in str(p))
    on = property(lambda s: (s.t / "on").read_text().split())
for v, d, want in (("0x1002", "", "keine"), ("0x10de", "", "fehlt"), ("0x10de", "nouveau", "nouveau")):
    p = PC(vendor=v, driver=d); p("--pruefen", uid="1000"); ok(p.out.strip() == want, f"found: {want}"); ok(p() == 0 and not p.files() and not p.on, f"{want}: nothing is changed")
p = PC(); ok(p("--pruefen", uid="1000") == 0 and p.out == "nvidia\n", "found: nvidia"); ok(p(uid="1000") == 1 and not p.files(), "only as root")
ok(p() == 0, "set up " + repr(p.out)); j = json.loads(p.read(P)); ok(j["rules"][0]["pattern"] == {"feature": "procname", "matches": "wmaker-alya"} and j["profiles"][0]["name"] == j["rules"][0]["profile"], "memory profile")
m = p.read(M); ok("modeset" not in m and "NVreg_PreserveVideoMemoryAllocations=1" in m and len(p.on) == 3, "sleep: option and services"); ok(p() == 0 and p.read(M) == m and len(p.on) == 3 and "Neustart" not in p.out, "a second time changes nothing")
ok(p("--undo") == 0 and not p.files() and not p.on and not list((p.t / "var/lib").iterdir()), "and taken back")
p = PC(modeset="N"); p(); ok("options nvidia_drm modeset=1 fbdev=1\n" in p.read(M), "modeset is switched on"); p = PC(modeset="N", fbdev=False, cmdline="nvidia-drm.modeset=0"); p(); ok("modeset=1\n" in p.read(M) and "Kernelzeile" in p.out, "older driver, and a warning about the boot loader")
p = PC(modeset="N"); p(); m = p.read(M); (p.t / "sys/module/nvidia_drm/parameters/modeset").write_text("Y\n"); p(); ok(p.read(M) == m, "a run after the restart keeps modeset"); (p.t / "proc/driver/nvidia/params").write_text("PreserveVideoMemoryAllocations: 1\n"); p(); ok(p.read(M) == m, "and the option for sleep")
p = PC(params="PreserveVideoMemoryAllocations: 0\nUseKernelSuspendNotifiers: 1\n"); p(); ok(p.files() == [P] and not p.on, "open driver that saves by itself: profile only")
p = PC(params="PreserveVideoMemoryAllocations: 1\n"); (p.t / "on").write_text("nvidia-suspend.service\n"); p(); ok(p.files() == [P] and len(p.on) == 3, "option set already: missing services"); p("--undo"); ok(p.on == ["nvidia-suspend.service"], "undo leaves what was on before")
p = PC(sleep=False); p(); ok(p.files() == [P] and "Ruhezustand" in p.out, "without the services the option stays off, or the computer could not sleep")
p = PC(systemd=False); p(); ok("NVreg_Preserve" in p.read(M) and not p.on, "OpenRC with the script for elogind"); p = PC(systemd=False, sleep=False); p(); ok(p.files() == [P] and "elogind" in p.out, "OpenRC without it")
print(n, "passed")
