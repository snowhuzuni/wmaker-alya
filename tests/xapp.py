"""Small X11 program: menu, text field, clipboard."""
import os
os.environ["GDK_BACKEND"] = "x11"
# The same on every computer
os.environ["GTK_THEME"] = "Adwaita"
import gi
gi.require_version("Gtk", "3.0"); gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk
save = lambda n, t="": open(n, "w").write(t)
win = Gtk.Window(title="X11-Testprogramm"); win.set_default_size(400, 250); win.connect("destroy", Gtk.main_quit)
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL); bar = Gtk.MenuBar(); top = Gtk.MenuItem(label="Datei"); menu = Gtk.Menu()
for n in ("Neu", "Laden", "Sichern"):
    i = Gtk.MenuItem(label=n); i.connect("activate", lambda _, n=n: save("menu-" + n)); menu.append(i)
top.set_submenu(menu); bar.append(top); box.pack_start(bar, False, False, 0)
entry = Gtk.Entry(); entry.connect("activate", lambda e: save("x-text", e.get_text())); box.pack_start(entry, False, False, 20)
win.add(box)
clip = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
def key(_, e):
    if e.keyval == Gdk.KEY_F5: clip.request_text(lambda _, t: save("x-paste", t or "nichts"))
    if e.keyval == Gdk.KEY_F6: clip.set_text("touch vonx11", -1)
win.connect("key-press-event", key)
win.show_all(); entry.grab_focus(); Gtk.main()
