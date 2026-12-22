"""A window that copies on "c", pastes on "v" and says which workspace state it wants. Arguments: NAME OUTFILE [TEXT]"""
import sys, gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk, GLib
name, out, text = sys.argv[1], sys.argv[2], (sys.argv[3] if len(sys.argv) > 3 else "hallo")
GLib.set_prgname(name); Gdk.set_program_class(name)
w = Gtk.Window(title=name); w.set_default_size(300, 200)
clip = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
def key(_, e):
    k = Gdk.keyval_name(e.keyval)
    if k == "c": clip.set_text(text, -1)
    if k == "v":
        p = clip.wait_for_image(); t = clip.wait_for_text()
        open(out, "w").write(f"image {p.get_width()}x{p.get_height()}" if p else f"text {t}")
w.connect("key-press-event", key); w.connect("destroy", Gtk.main_quit); w.show_all(); Gtk.main()
