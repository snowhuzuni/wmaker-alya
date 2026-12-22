"""A player on the session bus. Arguments: NAME STATUS LOGFILE [TITLE ARTIST]"""
import sys, dbus, dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True); name, status, log = sys.argv[1:4]; song = sys.argv[4:]; I = "org.mpris.MediaPlayer2.Player"; b = dbus.SessionBus(); n = dbus.service.BusName("org.mpris.MediaPlayer2." + name, b)
class P(dbus.service.Object):
    def say(self, t, s=None):
        global status
        status = s or status; open(log, "a").write(f"{name} {t}\n")
        if s: self.PropertiesChanged(I, {"PlaybackStatus": status}, [])
    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, i, c, v): pass
    def props(self):
        m = dbus.Dictionary({"mpris:length": dbus.Int64(200_000_000), "xesam:title": song[0], "xesam:artist": dbus.Array([song[1]], signature="s")} if song else {}, signature="sv")
        return {"PlaybackStatus": status, "Metadata": m, "Position": dbus.Int64(60_000_000)}
    @dbus.service.method(I)
    def PlayPause(self): self.say("PlayPause", "Paused" if status == "Playing" else "Playing")
    @dbus.service.method(I)
    def Play(self): self.say("Play", "Playing")
    @dbus.service.method(I)
    def Pause(self): self.say("Pause", "Paused")
    @dbus.service.method(I)
    def Stop(self): self.say("Stop", "Stopped")
    @dbus.service.method(I)
    def Next(self): self.say("Next")
    @dbus.service.method(I)
    def Previous(self): self.say("Previous")
    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, i, p): return self.props()[p]
    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, i): return self.props()
p = P(b, "/org/mpris/MediaPlayer2"); p.say("da"); GLib.MainLoop().run()
