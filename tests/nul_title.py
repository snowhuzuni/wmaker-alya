"""X11 titles and classes with a NUL byte (Proton's "ProtonFixes" window ended the session on 26.12.2026).
Usage: python3 tests/nul_title.py"""
import ctypes, os, socket, struct
from wmtest import *

def x_window():
    X = ctypes.CDLL("libX11.so.6"); P, L = ctypes.c_void_p, ctypes.c_ulong
    X.XOpenDisplay.restype = P; X.XDefaultRootWindow.restype = X.XInternAtom.restype = X.XCreateSimpleWindow.restype = L
    X.XDefaultRootWindow.argtypes = [P]; X.XInternAtom.argtypes = [P, ctypes.c_char_p, ctypes.c_int]
    X.XCreateSimpleWindow.argtypes = [P, L, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint, ctypes.c_uint, L, L]
    X.XChangeProperty.argtypes = [P, L, L, L, ctypes.c_int, ctypes.c_int, ctypes.c_char_p, ctypes.c_int]
    X.XMapWindow.argtypes = [P, L]; X.XFlush.argtypes = [P]
    d = X.XOpenDisplay(None); win = X.XCreateSimpleWindow(d, X.XDefaultRootWindow(d), 0, 0, 300, 200, 0, 0, 0xffffff)
    utf8 = X.XInternAtom(d, b"UTF8_STRING", 0)
    def prop(name, kind, data): X.XChangeProperty(d, win, X.XInternAtom(d, name, 0), kind, 8, 0, data, len(data))
    prop(b"WM_CLASS", 31, b"proton\0Pro\0ton\0"); prop(b"_NET_WM_NAME", utf8, b"ProtonFixes\0")
    X.XMapWindow(d, win); X.XFlush(d); time.sleep(2)
    prop(b"_NET_WM_NAME", utf8, b"Zweiter\0Titel\0\0"); X.XFlush(d); time.sleep(60)

def window_list():
    """Binds ext_foreign_toplevel_list_v1 as the desktop portal does and prints what arrives."""
    s = socket.socket(socket.AF_UNIX); s.connect(os.environ["XDG_RUNTIME_DIR"] + "/" + os.environ["WAYLAND_DISPLAY"])
    s.sendall(struct.pack("<IHHI", 1, 1, 12, 2)); buf = b""
    while data := s.recv(65536):
        buf += data
        while len(buf) >= 8 and len(buf) >= (size := struct.unpack_from("<H", buf, 6)[0]):
            obj, op = struct.unpack_from("<IH", buf); body, buf = buf[8:size], buf[size:]
            if obj == 2 and op == 0:
                name, n = struct.unpack_from("<II", body); iface = body[8:8 + n - 1]
                if iface == b"ext_foreign_toplevel_list_v1":
                    arg = struct.pack("<II", name, n) + body[8:8 + (n + 3) // 4 * 4] + struct.pack("<II", 1, 3)
                    s.sendall(struct.pack("<IHH", 2, 0, 8 + len(arg)) + arg); print("bound", flush=True)
            elif obj >= 0xff000000 and op in (2, 3):
                n = struct.unpack_from("<I", body)[0]; print("title" if op == 2 else "app", body[4:4 + n - 1].decode(), flush=True)

if __name__ == "__main__":
    if sys.argv[1:]: sys.exit({"x": x_window, "list": window_list}[sys.argv[1]]())
    w = WM(profile="release"); me = pathlib.Path(__file__).resolve(); out = w.tmp / "list"
    seen = lambda: out.read_text().splitlines() if out.exists() else []
    w(f"exec sh -c 'exec python3 {me} list > {out}'"); w.wait(lambda: "bound" in seen(), 10, "window list")
    w.wait(lambda: " DISPLAY=" in (w.tmp / "log").read_text(), 20, "XWayland")
    w(f"exec python3 {me} x"); w.wait(lambda: "title ProtonFixes" in seen(), 20, "title"); print("ok title with a trailing NUL")
    w.wait(lambda: "title Zweiter Titel" in seen(), 10, "changed title"); print("ok changed title with a NUL inside")
    assert not any("\0" in v["title"] + v["app"] for v in w.wins().values()); w.quit(); print("2 passed")
