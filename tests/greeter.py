"""Login screen against an imitated greetd. Usage: python3 tests/greeter.py [picture directory]
systemctl is replaced by a dummy, otherwise the test could switch this computer off."""
import json, pwd, socket, struct, sys, threading
from wmtest import *
OUT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(tempfile.mkdtemp()); OUT.mkdir(exist_ok=True)
tmp = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); me = pwd.getpwuid(os.getuid()).pw_name
base = tmp / "greetd"; (base / "state").mkdir(parents=True); (base / "looks" / me).mkdir(parents=True)
n = 0
def ok(c, what):
    global n
    if not c and w: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + repr(log)
    n += 1; print("ok", what, flush=True)

# 1. The desktop leaves its look for the login screen.
home = tmp / "home"; (home / "GNUstep/Defaults").mkdir(parents=True); (home / "Bilder").mkdir(); log = []
shutil.copy(ROOT / "assets/Themes/Checker.themed/checker.png" if (ROOT / "assets/Themes/Checker.themed/checker.png").exists() else next((ROOT / "assets").rglob("*.jpg"), None) or next((ROOT / "assets/Backgrounds").glob("*")), home / "Bilder/mein bild.png")
(home / "GNUstep/Defaults/WindowMaker").write_text('{ WorkspaceBack = (spixmap, "~/Bilder/mein bild.png", black); MenuTitleBack = (hgradient, "rgb:80/00/00", "rgb:20/00/00"); KeyboardLayout = us; HotCorners = YES; RunKey = "Mod1+F2"; }')
w = WM(profile="release", home=home, extra={"ALYA_GREETD_DIR": base})
look = base / "looks" / me
w.wait(lambda: (look / "Defaults/WindowMaker").exists(), what="look"); t = (look / "Defaults/WindowMaker").read_text()
ok((look / "Library/WindowMaker/Pixmaps/mein bild.png").exists() and "~/" not in t, "the wallpaper is copied")
ok("rgb:80/00/00" in t and "KeyboardLayout = us" in t, "colours and keyboard are copied"); ok("HotCorner" not in t and "RunKey" not in t, "nothing else is")
(home / "GNUstep/Defaults/WindowMaker").write_text('{ MenuTitleBack = (hgradient, "rgb:00/60/00", "rgb:00/10/00"); WorkspaceBack = (dgradient, "rgb:20/40/30", "rgb:60/90/70"); KeyboardLayout = us; }')
w.wait(lambda: "rgb:00/60/00" in (look / "Defaults/WindowMaker").read_text(), what="update"); time.sleep(.3)
ok(not list((look / "Library/WindowMaker/Pixmaps").iterdir()), "changes follow, old pictures go"); w.quit()

# 2. Log in.
path = tmp / "greetd.sock"; srv = socket.socket(socket.AF_UNIX); srv.bind(str(path)); srv.listen()
def serve():
    while True:
        c, _ = srv.accept(); stage = None
        def rx(k):
            b = b""
            while len(b) < k:
                d = c.recv(k - len(b))
                if not d: raise EOFError
                b += d
            return b
        def tx(**m): d = json.dumps(m).encode(); c.sendall(struct.pack("=I", len(d)) + d)
        try:
            while True:
                m = json.loads(rx(struct.unpack("=I", rx(4))[0])); log.append(m)
                if m["type"] == "create_session":
                    if stage: tx(type="error", error_type="error", description="a session is already being configured"); continue
                    stage = "pw"; tx(type="auth_message", auth_message_type="secret", auth_message="Password: ")
                elif m["type"] == "post_auth_message_response":
                    time.sleep(.3)
                    if stage == "pw" and m["response"] == "geheim": stage = "info"; tx(type="auth_message", auth_message_type="info", auth_message="Bitte den zweiten Faktor bereithalten")
                    elif stage == "info": stage = "code"; tx(type="auth_message", auth_message_type="visible", auth_message="Verification code:")
                    elif stage == "code" and m["response"] == "123456": stage = "ready"; tx(type="success")
                    else: tx(type="error", error_type="auth_error", description="pam_authenticate: AUTH_ERR")
                elif m["type"] == "cancel_session": stage = None; tx(type="success")
                elif m["type"] == "start_session": tx(type="success")
        except EOFError: pass
threading.Thread(target=serve, daemon=True).start()
ses = tmp / "ses"; (ses / "wayland-sessions").mkdir(parents=True); (ses / "xsessions").mkdir()
(ses / "wayland-sessions/wmaker-alya.desktop").write_text("[Desktop Entry]\nName=Window Maker Alya\nExec=/usr/local/bin/wmaker-alya-session\nDesktopNames=WindowMaker\n")
(ses / "wayland-sessions/plasma.desktop").write_text("[Desktop Entry]\nName=Plasma (Wayland)\nExec=/usr/lib/plasma-dbus-run-session-if-needed /usr/bin/startplasma-wayland\nDesktopNames=KDE\n")
(ses / "xsessions/i3.desktop").write_text("[Desktop Entry]\nName=i3\nExec=i3\n")
fake = tmp / "bin"; fake.mkdir(); (fake / "systemctl").write_text(f'#!/bin/sh\necho "$@" >> {tmp}/power\n'); (fake / "systemctl").chmod(0o755); shutil.copy(fake / "systemctl", fake / "loginctl")
gh = tmp / "gh"; gh.mkdir()
def greeter(**k): return WM(profile="release", home=gh, size="1280x800", sizes=["1000x700"], args=["--greeter", str(ROOT / "target/release/alya-wmaker-greetd")],
    extra={"ALYA_GREETD_DIR": base, "GREETD_SOCK": path, "ALYA_SESSION_DIRS": ses, "WMAKER_USER_ROOT": look, "PATH": f"{fake}:{os.environ['PATH']}", **k})
def state(): return next(l for l in w("dump") if l.startswith("lock "))
def menus(): return any(l.startswith("menu ") for l in w("dump"))
w = greeter(); ok(state().startswith("lock true"), "shut from the first moment"); w("click 100 100 3"); ok(not menus(), "no menu")
w.wait(lambda: "surfaces 2" in state(), what="login screen"); time.sleep(.8); w(f"shot {OUT}/login.png")
def keys(s):
    for c in s: w("key " + {" ": "space"}.get(c, c))
w("key Mod1+F12"); w("key Mod1+Shift+F12"); w("key Mod1+Shift+F11"); ok(not menus(), "no shortcuts")
X, Y = (1280 - 460) // 2, (800 - 350) // 2
keys("falsch"); w("key Return"); time.sleep(.15); w(f"shot {OUT}/prueft.png"); time.sleep(.8); w(f"shot {OUT}/falsch.png")
ok([m["type"] for m in log] == ["create_session", "post_auth_message_response", "cancel_session"] and log[0]["username"] == me, "a wrong password is refused and cleared away"); ok(state().startswith("lock true surfaces 2"), "still shut")
w("key F3"); time.sleep(.2); w(f"shot {OUT}/sitzungen.png"); w("key Up"); w("key Up"); w("key Return"); time.sleep(.2)
log.clear(); keys("geheim"); w("key Return"); time.sleep(1.2); w(f"shot {OUT}/faktor.png")
ok([m["type"] for m in log] == ["create_session", "post_auth_message_response", "post_auth_message_response"] and "response" not in log[2], "a message needs no answer, the next question is shown")
w("key Escape"); time.sleep(.5); ok(log[-1]["type"] == "cancel_session", "Escape cancels")
# mouse: open the session menu and take the first entry
row = Y + 25 + 92 + 76 + 30 + 13; w(f"click {X + 250} {row}"); time.sleep(.3); w(f"move {X + 200} {row + 60}"); time.sleep(.2); w(f"shot {OUT}/menue.png"); w("key Escape")
# switch off, restart, suspend: only with the dummy
for k, what in enumerate(("suspend", "reboot", "poweroff")):
    w(f"click {X + 60 + k * 100} {Y + 350 - 27}"); time.sleep(.4)
ok((tmp / "power").read_text().split() == ["suspend", "reboot", "poweroff"], "the three buttons")
# a crash of the login screen
pid = [int(p.name) for p in pathlib.Path("/proc").glob("[0-9]*") if (p / "cmdline").exists() and (p / "cmdline").read_bytes().startswith(str(ROOT / "target/release/alya-wmaker-greetd").encode())]
ok(len(pid) == 1, "one login screen"); os.kill(pid[0], 9); time.sleep(.5); ok(state().startswith("lock true"), "shut after a crash")
w.wait(lambda: "surfaces 2" in state(), t=9, what="restart"); ok(True, "comes back after a crash"); time.sleep(.5)
log.clear(); w("key F3"); w("key Up"); w("key Return"); keys("geheim"); w("key Return"); time.sleep(1.2); keys("123456"); w(f"shot {OUT}/code.png")
try: w("key Return")
except SystemExit: pass
w.p.wait(8); last = log[-1]; ok(last["type"] == "start_session", "the session is started, then everything ends"); print(last)
ok("XDG_SESSION_TYPE=" in " ".join(last["env"]), "with its environment")
saved = (base / "state/last").read_text(); ok(me in saved and (base / "state/user").read_text() == me, "user and session are remembered"); print(saved)
w = None; print(n, "passed")
