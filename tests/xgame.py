"""Behaves like an old X11 game. Commands come from the file named in argv[1], one per line; events go to argv[1].out."""
import sys, time, os
from Xlib import X, Xatom, display
from Xlib.ext import randr
d = display.Display(); s = d.screen(); root = s.root; out = open(sys.argv[1] + ".out", "w", buffering=1); say = lambda *a: print(*a, file=out)
A = d.intern_atom; wins = {}; w = None
def make(n, ww, hh, **k):
    global w
    w = root.create_window(0, 0, ww, hh, 0, s.root_depth, background_pixel=k.pop("bg", 0xcc2020), event_mask=X.KeyPressMask | X.ButtonPressMask | X.StructureNotifyMask | X.ExposureMask, **k)
    w.set_wm_name(n); w.set_wm_class(n, n); return w
def bare(): w.change_property(A("_MOTIF_WM_HINTS"), A("_MOTIF_WM_HINTS"), 32, [2, 0, 0, 0, 0])
def mode(ww, hh):
    r = randr.get_screen_resources_current(root); c = r.crtcs[0]; i = randr.get_crtc_info(d, c, r.config_timestamp) if False else d.xrandr_get_crtc_info(c, r.config_timestamp)
    m = next((m.id for m in r.modes if (m.width, m.height) == (ww, hh)), None); say("modes", sorted({(m.width, m.height) for m in r.modes}))
    if m: d.xrandr_set_crtc_config(c, r.config_timestamp, i.x, i.y, m, i.rotation, i.outputs); say("mode", ww, hh)
def state(on, name):
    e = __import__("Xlib.protocol.event", fromlist=["x"]).ClientMessage(window=w, client_type=A("_NET_WM_STATE"), data=(32, [on, A(name), 0, 1, 0])); root.send_event(e, event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask)
gc = None; pos = 0; say("ready")
while True:
    t = open(sys.argv[1]).read() if os.path.exists(sys.argv[1]) else ""
    while "\n" in t[pos:]:
        l = t[pos:].split("\n", 1)[0]; pos += len(l) + 1
        try: exec(l); d.sync(); say("did", l)
        except Exception as e: say("error", l, repr(e))
    while d.pending_events():
        e = d.next_event()
        if e.type == X.ConfigureNotify: say("size", e.width, e.height, "at", e.x, e.y)
        if e.type == X.KeyPress: say("key", e.detail)
        if e.type == X.ButtonPress: say("click", e.event_x, e.event_y, e.window.get_wm_name())
    time.sleep(.03)
