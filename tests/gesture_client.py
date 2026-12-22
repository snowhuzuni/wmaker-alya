"""A window that writes down how far two fingers moved apart. Argument: OUTFILE"""
import sys, gi; gi.require_version("Gtk", "4.0")
from gi.repository import Gtk
def up(app):
    w = Gtk.ApplicationWindow(application=app, title="gesten"); w.set_default_size(400, 300)
    z = Gtk.GestureZoom(); z.connect("scale-changed", lambda _, s: open(sys.argv[1], "a").write(f"{s:.2f}\n")); w.add_controller(z); w.present()
a = Gtk.Application(application_id="org.alya.gesten"); a.connect("activate", up); a.run([])
