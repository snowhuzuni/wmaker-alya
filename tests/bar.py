"""A bar or launcher like those for sway, for tests. Arguments: bar|launcher|wall OUTFILE"""
import sys, ctypes; ctypes.CDLL("libgtk4-layer-shell.so.0")
import gi; gi.require_version("Gtk", "4.0"); gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gtk, Gtk4LayerShell as L, GLib
kind, out = sys.argv[1:3]
def say(t): open(out, "a").write(t + "\n")
def up(app):
    w = Gtk.ApplicationWindow(application=app); L.init_for_window(w); L.set_namespace(w, kind); E = L.Edge
    if kind == "bar":
        L.set_layer(w, L.Layer.TOP); [L.set_anchor(w, e, True) for e in (E.TOP, E.LEFT, E.RIGHT)]; L.auto_exclusive_zone_enable(w); L.set_keyboard_mode(w, L.KeyboardMode.ON_DEMAND)
        b = Gtk.Box(); m = Gtk.MenuButton(label="Menue"); p = Gtk.Popover(); q = Gtk.Button(label="Eintrag"); q.connect("clicked", lambda *_: say("eintrag")); p.set_child(q); m.set_popover(p)
        k = Gtk.Button(label="Knopf"); k.connect("clicked", lambda *_: say("knopf")); e = Gtk.Entry(); e.connect("changed", lambda e: say("text " + e.get_text())); [b.append(x) for x in (m, k, e)]; w.set_child(b); w.set_default_size(-1, 40)
    elif kind == "launcher":
        L.set_layer(w, L.Layer.OVERLAY); L.set_keyboard_mode(w, L.KeyboardMode.EXCLUSIVE); e = Gtk.Entry(); e.connect("changed", lambda e: say("text " + e.get_text())); e.connect("activate", lambda *_: app.quit()); w.set_child(e); w.set_default_size(300, 60)
    else:
        L.set_layer(w, L.Layer.BACKGROUND); [L.set_anchor(w, e, True) for e in (E.TOP, E.LEFT, E.RIGHT, E.BOTTOM)]; L.set_exclusive_zone(w, -1); w.set_child(Gtk.Label(label="Tapete"))
    w.present(); say("da")
a = Gtk.Application(application_id="org.alya." + kind); a.connect("activate", up); a.run([])
