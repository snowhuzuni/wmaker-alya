"""Stands in for NetworkManager, BlueZ and power-profiles-daemon on the bus in $DBUS_SYSTEM_BUS_ADDRESS. Arguments: LOGFILE [bluez]: only BlueZ"""
import os, sys
import dbus, dbus.service, dbus.bus
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib
DBusGMainLoop(set_as_default=True)
bus = dbus.bus.BusConnection(os.environ["DBUS_SYSTEM_BUS_ADDRESS"])
PROP = "org.freedesktop.DBus.Properties"; NM = "org.freedesktop.NetworkManager"; ROOT = "/org/freedesktop/NetworkManager"
def log(*a): print(*a, file=open(sys.argv[1], "a"), flush=True)
O, S, U, Y, B = dbus.ObjectPath, dbus.String, dbus.UInt32, dbus.Byte, dbus.Boolean

class Obj(dbus.service.Object):
    def __init__(self, path, **ifaces): self.path, self.p = path, {k.replace("_", "."): v for k, v in ifaces.items()}; super().__init__(bus, path)
    @dbus.service.method(PROP, in_signature="ss", out_signature="v")
    def Get(self, i, k): return self.p[i][k]
    @dbus.service.method(PROP, in_signature="s", out_signature="a{sv}")
    def GetAll(self, i): return self.p.get(i, {})
    @dbus.service.method(PROP, in_signature="ssv")
    def Set(self, i, k, v): log("set", k, v); self.p[i][k] = type(self.p[i][k])(v)
def ap(n, ssid, pct, flags, rsn): return Obj(f"{ROOT}/AccessPoint/{n}", **{f"{NM}.AccessPoint": dict(Ssid=dbus.ByteArray(ssid.encode()), Strength=Y(pct), Flags=U(flags), WpaFlags=U(0), RsnFlags=U(rsn))})
aps = [ap(1, "Heimnetz", 82, 1, 0x188), ap(2, "Nachbar", 40, 1, 0x188), ap(3, "Café offen", 55, 0, 0), ap(4, "Firma", 30, 1, 0x288), ap(5, "Heimnetz", 20, 1, 0x188)]
if os.environ.get("MANY"): aps += [ap(10 + i, f"Netz {i:02}", 29 - i, 1, 0x188) for i in range(14)]
W = f"{NM}.Device.Wireless"; D = f"{NM}.Device"; A = f"{NM}.Connection.Active"
class Dev(Obj):
    @dbus.service.method(W, in_signature="a{sv}")
    def RequestScan(self, o): log("scan")
    @dbus.service.method(D)
    def Disconnect(self): log("disconnect"); self.p[W]["ActiveAccessPoint"] = O("/"); self.p[D]["State"] = U(30)
dev = Dev(f"{ROOT}/Devices/1", **{D: dict(DeviceType=U(2), State=U(100)), W: dict(ActiveAccessPoint=O(aps[0].path), AccessPoints=dbus.Array([O(a.path) for a in aps], signature="o"))})
class Conn(Obj):
    def __init__(self, n, ssid): self.ssid = ssid; super().__init__(f"{ROOT}/Settings/{n}")
    @dbus.service.method(f"{NM}.Settings.Connection", out_signature="a{sa{sv}}")
    def GetSettings(self): return {"connection": {"id": self.ssid}, "802-11-wireless": {"ssid": dbus.ByteArray(self.ssid.encode())}, "802-11-wireless-security": {"key-mgmt": "wpa-psk", "psk-flags": U(1)}}
    @dbus.service.method(f"{NM}.Settings.Connection", in_signature="a{sa{sv}}")
    def Update(self, s): x = s["802-11-wireless-security"]; log("update", self.ssid, x["psk"], x["psk-flags"])
    @dbus.service.method(f"{NM}.Settings.Connection")
    def Delete(self): log("delete", self.ssid); conns.remove(self); self.remove_from_connection()
conns = [Conn(1, "Heimnetz")]
class Settings(Obj):
    @dbus.service.method(f"{NM}.Settings", out_signature="ao")
    def ListConnections(self): return [O(c.path) for c in conns]
settings = Settings(f"{ROOT}/Settings"); count = [1]; keep = []
def activate(path, good):
    a = Obj(f"{ROOT}/Active/{count[0]}", **{A: dict(State=U(1))}); count[0] += 1; keep.append(a); dev.p[D]["State"] = U(60); dev.p[W]["ActiveAccessPoint"] = O("/")
    def done(): a.p[A]["State"] = U(2 if good else 4); dev.p[D]["State"] = U(100 if good else 30); dev.p[W]["ActiveAccessPoint"] = O(path if good else "/"); return False
    GLib.timeout_add(900, done); return O(a.path)
class Nm(Obj):
    @dbus.service.method(NM, out_signature="ao")
    def GetDevices(self): return [O(dev.path)]
    @dbus.service.method(NM, in_signature="ooo", out_signature="o")
    def ActivateConnection(self, c, d, a): log("activate", c); return activate(a, True)
    @dbus.service.method(NM, in_signature="a{sa{sv}}oo", out_signature="oo")
    def AddAndActivateConnection(self, s, d, a):
        sec = s.get("802-11-wireless-security", {}); log("add", sec.get("key-mgmt"), sec.get("psk")); ssid = bytes(next(x for x in aps if x.path == a).p[f"{NM}.AccessPoint"]["Ssid"]).decode()
        c = Conn(10 + count[0], ssid); conns.append(c); return O(c.path), activate(a, not sec or sec["psk"] == "richtig123")
nm = Nm(ROOT, **{NM: dict(WirelessEnabled=B(True))})

BZ = "org.bluez"; AD, DV, BT = f"{BZ}.Adapter1", f"{BZ}.Device1", f"{BZ}.Battery1"; agent = []
class Bd(Obj):
    @dbus.service.method(DV)
    def Connect(self): log("connect", self.p[DV]["Alias"]); self.p[DV]["Connected"] = B(True)
    @dbus.service.method(DV)
    def Disconnect(self): log("unconnect", self.p[DV]["Alias"]); self.p[DV]["Connected"] = B(False)
    @dbus.service.method(DV, async_callbacks=("ok", "err"))
    def Pair(self, ok, err):
        who, path = agent[-1]; a = dbus.Interface(bus.get_object(who, path), f"{BZ}.Agent1")
        def paired(*_): log("paired"); self.p[DV]["Paired"] = B(True); ok()
        def wrong(e): log("rejected", e.get_dbus_name()); a.DisplayPasskey(O(self.path), U(4711), dbus.UInt16(0), reply_handler=paired, error_handler=err)
        a.RequestConfirmation(O("/org/bluez/hci0/dev_FREMD"), U(1), reply_handler=lambda: log("WRONG: accepted a stranger"), error_handler=wrong)
def bd(n, name, paired, con, bat=None):
    d = dict(Alias=S(name or n), Paired=B(paired), Connected=B(con), Trusted=B(False)); d.update(Name=S(name)) if name else None
    return Bd(f"/org/bluez/hci0/dev_{n}", **({DV: d} | ({BT: dict(Percentage=Y(bat))} if bat else {})))
devs = [bd("01", "Kopfhörer", True, True, 70), bd("02", "Maus", True, False)]
class Ad(Obj):
    @dbus.service.method(AD)
    def StartDiscovery(self): log("search"); self.p[AD]["Discovering"] = B(True); have = {d.path[-2:] for d in devs}; devs.extend(bd(n, t, False, False) for n, t in (("03", "Tastatur"), ("04", "")) if n not in have)
    @dbus.service.method(AD)
    def StopDiscovery(self): log("search ends"); self.p[AD]["Discovering"] = B(False)
    @dbus.service.method(AD, in_signature="o")
    def RemoveDevice(self, p): d = next(d for d in devs if d.path == p); log("remove", d.p[DV]["Alias"]); devs.remove(d); d.remove_from_connection()
ad = Ad("/org/bluez/hci0", **{AD: dict(Powered=B(True), Discovering=B(False))})
class Root(dbus.service.Object):
    @dbus.service.method("org.freedesktop.DBus.ObjectManager", out_signature="a{oa{sa{sv}}}")
    def GetManagedObjects(self): return {O(x.path): x.p for x in [ad, *devs]}
class Mgr(dbus.service.Object):
    @dbus.service.method(f"{BZ}.AgentManager1", in_signature="os", sender_keyword="who")
    def RegisterAgent(self, p, cap, who=None): log("agent", cap); agent.append((who, p))
    @dbus.service.method(f"{BZ}.AgentManager1", in_signature="o")
    def UnregisterAgent(self, p): log("agent leaves")
root, mgr = Root(bus, "/"), Mgr(bus, "/org/bluez")
PP = "org.freedesktop.UPower.PowerProfiles"
pp = Obj("/org/freedesktop/UPower/PowerProfiles", **{PP: dict(ActiveProfile=S("balanced"), Profiles=dbus.Array([{"Profile": S(n)} for n in ("power-saver", "balanced", "performance")], signature="a{sv}"))})
names = [dbus.service.BusName(n, bus) for n in ((BZ,) if "bluez" in sys.argv else (NM, BZ, PP))]
log("ready"); GLib.MainLoop().run()
