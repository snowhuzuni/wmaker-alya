"""A browser with a video on the session bus. Arguments: NAME POSITION LENGTH SPEED (seconds; it always claims normal speed, as browsers do)"""
import sys, time, dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True); name = sys.argv[1]; pos, length, speed = map(float, sys.argv[2:5]); t0 = time.time()
b = dbus.SessionBus(); n = dbus.service.BusName("org.mpris.MediaPlayer2." + name, b)
class P(dbus.service.Object):
    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, i, p):
        m = dbus.Dictionary({"mpris:length": dbus.Int64(min(length * 1e6, 2**63 - 1025)), "xesam:title": "Video"}, signature="sv")
        return {"PlaybackStatus": "Playing", "Rate": 1.0, "Metadata": m, "Position": dbus.Int64((pos + (time.time() - t0) * speed) * 1e6)}[p]
p = P(b, "/org/mpris/MediaPlayer2"); GLib.MainLoop().run()
