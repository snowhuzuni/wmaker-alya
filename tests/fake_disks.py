"""Stands in for UDisks2 on $DBUS_SYSTEM_BUS_ADDRESS. Arguments: LOGFILE. Commands on standard input: plug NAME, pull NAME, busy, free"""
import os, sys
import dbus, dbus.service, dbus.bus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True); bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"]); U = "org.freedesktop.UDisks2"; R = "/org/freedesktop/UDisks2"; LOG = sys.argv[1]
def log(*a): print(*a, file=open(LOG, "a"), flush=True)
S, B, O = dbus.String, dbus.Boolean, dbus.ObjectPath; busy = [False]; objs = {}
class Busy(dbus.DBusException): _dbus_error_name = f"{U}.Error.DeviceBusy"
class Root(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.ObjectManager", out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self): return dbus.Dictionary({O(k): v.p for k, v in objs.items()}, signature="oa{sa{sv}}")
    @dbus.service.signal("org.freedesktop.DBus.ObjectManager", signature="oa{sa{sv}}")
    def InterfacesAdded(self, o, i): pass
    @dbus.service.signal("org.freedesktop.DBus.ObjectManager", signature="oas")
    def InterfacesRemoved(self, o, i): pass
class Obj(dbus.service.Object):
    def __init__(self, path, p): self.path, self.p = path, p; super().__init__(bus, path); objs[path] = self; root.InterfacesAdded(O(path), dbus.Dictionary(p, signature="sa{sv}"))
    def mp(self, *l): self.p[f"{U}.Filesystem"]["MountPoints"] = dbus.Array([dbus.ByteArray(x.encode() + b"\0") for x in l], signature="ay"); root.InterfacesAdded(O(self.path), dbus.Dictionary(self.p, signature="sa{sv}"))
    @dbus.service.method(f"{U}.Filesystem", in_signature="a{sv}", out_signature="s")
    def Mount(self, o): d = os.environ["HOME"] + "/" + (self.path.rsplit("/")[-1]); os.makedirs(d, exist_ok=True); log("mount", self.path.rsplit("/")[-1]); self.mp(d); return d
    @dbus.service.method(f"{U}.Filesystem", in_signature="a{sv}")
    def Unmount(self, o):
        if busy[0]: log("busy"); raise Busy("target is busy")
        log("unmount", self.path.rsplit("/")[-1]); self.mp()
    @dbus.service.method(f"{U}.Drive", in_signature="a{sv}")
    def PowerOff(self, o): log("poweroff", self.path.rsplit("/")[-1]); GLib.timeout_add(100, pull, self.path.rsplit("/")[-1])
    @dbus.service.method(f"{U}.Drive", in_signature="a{sv}")
    def Eject(self, o): log("eject", self.path.rsplit("/")[-1]); GLib.timeout_add(100, pull, self.path.rsplit("/")[-1])
root = Root(bus, R); D = {
    "intern": (dict(Vendor="", Model="NVMe", ConnectionBus="", Removable=False, CanPowerOff=False), [("System", 500e9, "ext4", True)]),
    "stick": (dict(Vendor="SanDisk", Model="Ultra", ConnectionBus="usb", Removable=True, Ejectable=True, CanPowerOff=True, SiblingId="1"), [("FOTOS", 16e9, "vfat", False)]),
    "karte": (dict(Vendor="Generic", Model="Reader", ConnectionBus="usb", Media="flash_sdxc", Removable=True, Ejectable=True, CanPowerOff=True, SiblingId="2"), [("", 64e9, "exfat", False)]),
    "platte": (dict(Vendor="WD", Model="Elements", ConnectionBus="usb", Removable=False, Ejectable=False, CanPowerOff=True, SiblingId="3"), [("Backup", 2e12, "ext4", False), ("", 1e12, "ntfs", False)])}
def plug(n):
    d, parts = D[n]; dp = f"{R}/drives/{n}"; Obj(dp, {f"{U}.Drive": {k: B(v) if isinstance(v, bool) else S(v) for k, v in d.items()}})
    for i, (label, size, fs, system) in enumerate(parts): Obj(f"{R}/block_devices/{n}{i}", {f"{U}.Block": dict(Drive=O(dp), IdUsage=S("filesystem"), IdLabel=S(label), IdType=S(fs), Size=dbus.UInt64(int(size)), HintSystem=B(system), HintIgnore=B(False), CryptoBackingDevice=O("/")), f"{U}.Filesystem": dict(MountPoints=dbus.Array([], signature="ay"))})
def pull(n):
    for k in [k for k in objs if k.endswith("/drives/" + n) or k.rsplit("/")[-1].startswith(n)]: o = objs.pop(k); o.remove_from_connection(); root.InterfacesRemoved(O(k), list(o.p))
    return False
def cmd(f, _):
    l = f.readline().split()
    if not l: return False
    {"plug": plug, "pull": pull}.get(l[0], lambda *_: busy.__setitem__(0, l[0] == "busy"))(*l[1:]); log("done", *l); return True
plug("intern"); name = dbus.service.BusName(U, bus); GLib.io_add_watch(sys.stdin, GLib.IO_IN, cmd); log("ready"); GLib.MainLoop().run()
