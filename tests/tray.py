"""A fake tray icon with a menu, for extras.py. Writes the chosen entries to the file given."""
import sys, dbus, dbus.service, dbus.mainloop.glib
from gi.repository import GLib
dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
class Item(dbus.service.Object):
    P = {"Id": "test", "Title": "Testsymbol", "Status": "Active", "Category": "ApplicationStatus", "IconName": "firefox", "Menu": dbus.ObjectPath("/Menu"), "ItemIsMenu": False}
    @dbus.service.method("org.freedesktop.DBus.Properties", "ss", "v")
    def Get(self, i, k): return self.P[k]
    @dbus.service.method("org.freedesktop.DBus.Properties", "s", "a{sv}")
    def GetAll(self, i): return self.P
    @dbus.service.method("org.kde.StatusNotifierItem", "ii")
    def Activate(self, x, y): log("activate")
def log(t): open(sys.argv[1], "a").write(t + "\n")
def node(i, sub=(), **p): return dbus.Struct((dbus.Int32(i), dbus.Dictionary({k.replace("_", "-"): v for k, v in p.items()}, signature="sv"), dbus.Array(sub, signature="v")), signature="ia{sv}av")
class Menu(dbus.service.Object):
    @dbus.service.method("com.canonical.dbusmenu", "iias", "u(ia{sv}av)")
    def GetLayout(self, p, d, n):
        return 1, node(0, [node(1, label="_Öffnen"), node(2, type="separator"), node(3, label="Stumm", toggle_type="checkmark", toggle_state=dbus.Int32(1)),
                           node(4, [node(5, label="Online"), node(6, label="Abwesend")], label="Status", children_display="submenu"), node(7, label="Beenden")])
    @dbus.service.method("com.canonical.dbusmenu", "i", "b")
    def AboutToShow(self, i): return False
    @dbus.service.method("com.canonical.dbusmenu", "isvu", "")
    def Event(self, i, t, d, s): log(f"{t} {i}")
name = dbus.service.BusName("org.test.tray", bus)
a, b = Item(bus, "/StatusNotifierItem"), Menu(bus, "/Menu")
bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher").RegisterStatusNotifierItem("org.test.tray", dbus_interface="org.kde.StatusNotifierWatcher")
GLib.MainLoop().run()
