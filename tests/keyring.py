"""alya-wmaker-greetd-setup --keyring with other login managers, on a made-up /etc. Needs bwrap. Usage: python3 tests/keyring.py"""
import pathlib, shutil, subprocess, tempfile
ROOT = pathlib.Path(__file__).resolve().parent.parent; n = 0
def ok(c, what):
    global n
    assert c, what; n += 1; print("ok", what, flush=True)
def case(dm, pam, openrc=False, module=True, conf=None, lib=None, kwallet=False):
    t = pathlib.Path(tempfile.mkdtemp()); e = t / "etc"; (e / "pam.d").mkdir(parents=True); (t / "lib/security").mkdir(parents=True); (t / "run").mkdir(); (t / "libpam").mkdir()
    for k, v in pam.items(): (e / "pam.d" / k).write_text(v)
    for k, v in (lib or {}).items(): (t / "libpam" / k).write_text(v)
    if module: (t / "lib/security/pam_gnome_keyring.so").touch()
    if kwallet: (t / "lib/security/pam_kwallet5.so").touch()
    if openrc:
        (e / "runlevels/default").mkdir(parents=True); (e / "conf.d").mkdir()
        if dm: (e / "runlevels/default" / dm).touch()
        if conf: (e / "conf.d/display-manager").write_text(conf)
    else:
        (t / "run/systemd/system").mkdir(parents=True); (e / "systemd/system").mkdir(parents=True)
        if dm: (e / "systemd/system/display-manager.service").symlink_to(f"/usr/lib/systemd/system/{dm}.service")
    def run(*a, uid="0"):
        b = ["bwrap", "--unshare-user", "--uid", uid, "--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin", "--symlink", "usr/lib", "/lib64", "--bind", str(e), "/etc", "--bind", str(t / "run"), "/run",
             "--bind", str(t / "lib"), "/lib", "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", str(ROOT / "assets"), "/a"]
        b += ["--symlink", "/usr/lib/ld-linux-x86-64.so.2", "/lib/ld-linux-x86-64.so.2"] if False else []
        p = subprocess.run([*b, "--tmpfs", "/usr/lib/security", "--ro-bind", str(t / "libpam"), "/usr/lib/pam.d", "/usr/bin/sh", "/a/alya-wmaker-greetd-setup", *a], capture_output=True, text=True); return p.returncode, p.stdout + p.stderr
    return t, e / "pam.d", run
L = "auth include system-login\nsession include system-login"
def gut(name, dm, pam, **k):
    t, d, run = case(dm, {pam: L, "other": "x\n"}, **k); r = run("--keyring-pruefen", uid="1000"); ok(r == (0, f"/etc/pam.d/{pam}\n"), f"{name}: needed {r}")
    r = run("--keyring"); s = (d / pam).read_text(); ok(r[0] == 0 and s.startswith(L + "\n#") and s.count("pam_gnome_keyring") == 2 and "auto_start" in s, f"{name}: entered {r}")
    r = run("--keyring"); ok(r[0] == 0 and (d / pam).read_text() == s, f"{name}: only once"); ok(run("--keyring-pruefen")[0] == 1, f"{name}: no longer needed")
    r = run("--keyring-weg"); ok(r[0] == 0 and (d / pam).read_text() == L + "\n" and sorted(p.name for p in d.iterdir()) == sorted({pam, "other"}), f"{name}: and taken back"); shutil.rmtree(t)
gut("Gentoo, greetd (Noctalia)", "display-manager", "greetd", openrc=True, conf='CHECKVT=7\nDISPLAYMANAGER="greetd"\n')
gut("Gentoo, sddm", "display-manager", "sddm", openrc=True, conf="DISPLAYMANAGER=sddm # x\n")
gut("Artix, greetd", "greetd", "greetd", openrc=True); gut("Arch, greetd", "greetd", "greetd"); gut("Arch, ly", "ly@tty2", "ly"); gut("no login manager", None, "login"); gut("no login manager, OpenRC", None, "login", openrc=True)
for name, dm, pam, k in (("sddm has it already", "sddm", {"sddm": "-auth optional pam_gnome_keyring.so\n"}, {}), ("also below /usr/lib", "plasmalogin", {}, dict(lib={"plasmalogin": "-auth optional pam_gnome_keyring.so\n"})), ("GDM", "gdm", {}, {}), ("no gnome-keyring", "sddm", {"sddm": L}, dict(module=False))):
    t, d, run = case(dm, pam, **k); before = {p.name: p.read_text() for p in d.iterdir()}; a, r = run("--keyring-pruefen"), run("--keyring"); ok(a[0] == 1 and {p.name: p.read_text() for p in d.iterdir()} == before and r[0] == (name == "no gnome-keyring"), f"{name}: untouched ({r[1].splitlines()[0]})"); shutil.rmtree(t)
P = "password include system-auth\n"
t, d, run = case("greetd", {"greetd": "-auth optional pam_gnome_keyring.so\n", "passwd": P}); ok(run("--keyring-pruefen", uid="1000") == (0, "/etc/pam.d/passwd\n"), "passwd: needed although the login has it")
r = run("--keyring"); s = (d / "passwd").read_text(); ok(r[0] == 0 and s.startswith(P) and s.count("-password ") == 1, f"passwd: entered {r}"); run("--keyring"); ok((d / "passwd").read_text() == s and run("--keyring-pruefen")[0] == 1, "passwd: only once")
run("--keyring-weg"); ok((d / "passwd").read_text() == P, "passwd: taken back"); shutil.rmtree(t)
t, d, run = case("greetd", {"greetd": L, "passwd": P}); run("--keyring"); ok(all("pam_gnome_keyring" in (d / p).read_text() for p in ("greetd", "passwd")), "both at once"); run("--undo"); ok((d / "passwd").read_text() == P and (d / "greetd").read_text() == L + "\n", "both taken back"); shutil.rmtree(t)
K = "-auth optional pam_kwallet5.so\n"
for mod in (True, False):
    t, d, run = case("greetd", {"greetd": L}, module=mod, kwallet=True); ok(run("--keyring-pruefen", uid="1000") == (0, "/etc/pam.d/greetd\n"), f"kwallet: needed, gnome-keyring={mod}")
    run("--keyring"); s = (d / "greetd").read_text(); ok(s.count("pam_kwallet5") == 2 and s.count("pam_gnome_keyring") == 2 * mod, "kwallet: entered"); run("--keyring"); ok((d / "greetd").read_text() == s, "kwallet: only once")
    run("--keyring-weg"); ok((d / "greetd").read_text() == L + "\n", "kwallet: taken back"); shutil.rmtree(t)
t, d, run = case("sddm", {"sddm": K}, module=False, kwallet=True); ok(run("--keyring-pruefen")[0] == 1, "kwallet: SDDM has it already"); run("--keyring"); ok((d / "sddm").read_text() == K, "kwallet: SDDM untouched"); shutil.rmtree(t)

print(n, "passed")
