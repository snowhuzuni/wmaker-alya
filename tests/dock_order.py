"""Dragging tiles in the dock to another place. Usage: python3 tests/dock_order.py PICTURE_DIR"""
import sys
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True); n = 0
home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); D = home / "GNUstep/Defaults"; D.mkdir(parents=True)
(D / "WindowMaker").write_text("{ WindowPlacement = auto; SaverAfter = 0; }")
(home / "light/x").mkdir(parents=True); (home / "light/x/max_brightness").write_text("100"); (home / "light/x/brightness").write_text("50")
w = WM(profile="release", home=home)
X = 1280 - 32
def dock(): return {m[2].replace("dockapp.", ""): m[1] for l in w("dump") if (m := re.match(r"dock (\S+) (\S+) ", l))}
def order(): return [a for a, s in sorted(dock().items(), key=lambda i: int(i[1]))]
def slots(): return sorted(int(s) for s in dock().values())
def pos(a): return next((tuple(map(int, m.groups())) for l in w("dump") if (m := re.match(rf"dock \S+ dockapp.{a} .*pos=Some\(\((-?\d+), (-?\d+)\)\)", l))), None)
def ok(c, what):
    global n
    if not c: w(f"shot {OUT}/fehler.png")
    assert c, what + "\n" + "\n".join(w("dump")) + (home / "log").read_text()[-1500:]
    n += 1; print("ok", what, flush=True)
def grab(a, dx=32, dy=20):
    "takes a dockapp as a hand does: press, a few small steps"
    x, y = pos(a); w(f"move {x + dx} {y + dy}"); time.sleep(.1); w("down"); time.sleep(.1)
    for i in range(1, 5): w(f"move {x + dx - i * 3} {y + dy + i}"); time.sleep(.04)
    time.sleep(.15)
def drop(y, x=X): w(f"move {x} {y}"); time.sleep(.1); w("up"); time.sleep(.25)
apps = ["wmclock", "wmram", "wmcpuwatch", "wmgpu", "wmbright"]
for a in apps: w(f"exec {w.bin}/{a}" + (f" --sysfs {home}/light" if a == "wmbright" else "")); w.wait(lambda: pos(a), what=a)
time.sleep(1); ok(order() == apps and slots() == [1, 2, 3, 4, 5], "five dockapps, one below the other")
# a click is still a click
Dg = D / "wmgpu"; x, y = pos("wmgpu"); w(f"click {x + 30} {y + 30}"); time.sleep(.4); ok("Show = 1" in Dg.read_text(), "a click still reaches the dockapp")
# upwards, with a look at the preview
grab("wmgpu"); w(f"move {X} {64 + 20}"); time.sleep(.2); w(f"shot {OUT}/vorschau.png")
ok([pos(a)[1] for a in ("wmclock", "wmram", "wmcpuwatch", "wmbright")] == [128, 192, 256, 320], "the others make room while dragging")
w(f"move 600 400"); time.sleep(.1); ok([pos(a)[1] for a in ("wmclock", "wmram", "wmcpuwatch")] == [64, 128, 192], "and return when the pointer leaves the dock")
drop(64 + 20); ok(order() == ["wmgpu", "wmclock", "wmram", "wmcpuwatch", "wmbright"] and slots() == [1, 2, 3, 4, 5], "dragged from place 4 to the top")
ok("Show = 1" in Dg.read_text(), "dragging is no click")
# downwards
grab("wmgpu"); drop(3 * 64 + 30); ok(order() == ["wmclock", "wmram", "wmgpu", "wmcpuwatch", "wmbright"] and slots() == [1, 2, 3, 4, 5], "dragged down without a gap")
w(f"shot {OUT}/danach.png")
# on the topmost tile: stays
grab("wmclock"); drop(20); ok(order() == ["wmclock", "wmram", "wmgpu", "wmcpuwatch", "wmbright"], "dropped on the topmost tile nothing gets lost")
# slider of wmbright
b = home / "light/x/brightness"; x, y = pos("wmbright"); w(f"move {x + 12} {y + 56}"); w("down"); time.sleep(.1)
for i in range(12, 52, 4): w(f"move {x + i} {y + 56}"); time.sleep(.03)
time.sleep(.3); w("up"); time.sleep(.2); ok(int(b.read_text()) != 50 and order()[-1] == "wmbright", f"the slider still slides ({b.read_text().strip()})")
grab("wmbright", 30, 16); drop(64 + 30); ok(order()[0] == "wmbright", "next to the slider wmbright can be dragged")
# a gap takes up the shift, and free places stay possible
grab("wmcpuwatch"); drop(8 * 64 + 30); ok(slots() == [1, 2, 3, 4, 8], "to a free place")
grab("wmcpuwatch"); drop(2 * 64 + 30); ok(order() == ["wmbright", "wmcpuwatch", "wmclock", "wmram", "wmgpu"] and slots() == [1, 2, 3, 4, 5], "back between the others")
# out and in again
grab("wmclock"); drop(400, 600); ok("wmclock" not in dock(), "dragged out of the dock")
w("move 600 300"); w(f"shot {OUT}/lose.png"); w("move 32 768"); time.sleep(.1); w("down")
for i in range(1, 5): w(f"move {32 + i * 3} {768 - i}"); time.sleep(.04)
time.sleep(.15); drop(64 + 30); ok(order() == ["wmclock", "wmbright", "wmcpuwatch", "wmram", "wmgpu"] and slots() == [1, 2, 3, 4, 5], "and back in at the top, the others make room")
# a drawer is dragged between the dockapps and takes its contents along; inside, the order changes the same way
w(f"click {X} 30 3"); w("key Down"); w("key Return"); time.sleep(.2); ok("drawer 6 open=true auto=false" in w("dump"), "drawer added")
def hold(x, y): w(f"move {x} {y}"); time.sleep(.1); w("down"); w(f"move {x - 12} {y}"); time.sleep(.1)
for a in ("wmram", "wmgpu"): grab(a); drop(next(int(l.split()[1]) for l in w("dump") if l.startswith("drawer ")) * 64 + 30)
ok(dock()["wmram"] == "6+1" and dock()["wmgpu"] == "6+2", "two dockapps in the drawer")
grab("wmgpu"); drop(6 * 64 + 30, X - 64); ok(dock()["wmgpu"] == "6+1" and dock()["wmram"] == "6+2", "they change places in the drawer")
hold(X, 6 * 64 + 30); w(f"move {X} {2 * 64 + 30}"); w(f"shot {OUT}/schublade.png"); drop(2 * 64 + 30)
ok(dock() == {"wmclock": "1", "wmgpu": "2+1", "wmram": "2+2", "wmbright": "3", "wmcpuwatch": "4"} and "drawer 2 open=true auto=false" in w("dump"), "the drawer goes between the dockapps with its contents")
for a, t in (("wmram", 4), ("wmgpu", 4)): grab(a); drop(t * 64 + 30)
ok(dock()["wmgpu"] == "4" and dock()["wmram"] != "4" and not any("+" in s for s in dock().values()), "and out of the drawer between the others")
# the lock: nothing moves, but clicks and sliders work; it survives a restart
def lock():
    w(f"click {X} 30 3"); time.sleep(.2); w(f"shot {OUT}/sperre.png")
    for _ in range(2): w("key Down")
    w("key Return"); time.sleep(.3)
def clip(): return next(l.split("at=")[1] for l in w("dump") if l.startswith("clipstate"))
def clip_xy(): return tuple(map(int, re.findall(r"-?\d+", clip())))
def clip_icons(): return sorted(l for l in w("dump") if l.startswith("clip "))
def lock_clip():
    "the lock is the last entry of the Clip's menu"
    cx, cy = clip_xy(); w(f"click {cx + 32} {cy + 32} 3"); time.sleep(.2); w(f"shot {OUT}/sperre-clip.png"); w("key Up"); w("key Return"); time.sleep(.3)
def drag_clip(x, y): cx, cy = clip_xy(); hold(cx + 32, cy + 32); w(f"move {x} {y}"); time.sleep(.1); w("up"); time.sleep(.3)
ok("docklock false" in w("dump") and "cliplock false" in w("dump"), "nothing is locked at first")
lock(); ok("docklock true" in w("dump") and "cliplock false" in w("dump"), "the dock alone is locked from the menu of the topmost tile")
c = clip(); drag_clip(500, 400); ok(clip() != c, "dock locked: the Clip can still be dragged"); drag_clip(5, 5); ok(clip() == c, "and back")
before = dock(); grab("wmgpu"); w(f"shot {OUT}/gesperrt.png"); drop(64 + 20); ok(dock() == before, "locked: a dockapp stays")
grab("wmgpu"); drop(400, 600); ok(dock() == before, "locked: a dockapp does not leave the dock")
x, y = pos("wmgpu"); w(f"move {x + 1} {y + 30}"); w("down"); w(f"move {x - 200} 500"); time.sleep(.1); w("up"); time.sleep(.2); ok(dock() == before, "locked: not by its rim either")
at = pos("wmclock"); hold(X, 20); w("move 300 500"); time.sleep(.1); w("up"); time.sleep(.2); ok(pos("wmclock") == at, "locked: the dock itself stays")
s = Dg.read_text(); x, y = pos("wmgpu"); w(f"click {x + 30} {y + 30}"); time.sleep(.4); ok(Dg.read_text() != s, "locked: a click still reaches the dockapp")
v = b.read_text(); x, y = pos("wmbright"); w(f"move {x + 12} {y + 56}"); w("down"); time.sleep(.1)
for i in range(12, 40, 4): w(f"move {x + i} {y + 56}"); time.sleep(.03)
time.sleep(.3); w("up"); time.sleep(.2); ok(b.read_text() != v and dock() == before, "locked: the slider still slides")
def again():
    global w
    w.quit(); w = WM(profile="release", home=home); w.wait(lambda: pos("wmclock"), what="restart"); time.sleep(1)
again(); ok("docklock true" in w("dump") and "cliplock false" in w("dump") and dock() == before, "the lock of the dock survives a restart, the Clip stays free")
lock(); ok("docklock false" in w("dump"), "unlocked"); grab("wmgpu"); drop(64 + 30); ok(dock() != before, "and dockapps can be dragged again")
# the Clip alone: it and its icons stay, the dock is free
grab("wmram"); drop(96, 32); ok(len(clip_icons()) == 1 and "wmram" not in dock(), "a dockapp goes to the Clip")
lock_clip(); ok("cliplock true" in w("dump") and "docklock false" in w("dump"), "the Clip alone is locked from its menu")
c = clip(); drag_clip(500, 400); ok(clip() == c, "Clip locked: it stays")
def clip_icon(): return next(tuple(map(int, m.groups())) for l in clip_icons() if (m := re.search(r"pos=Some\(\((-?\d+), (-?\d+)\)\)", l)))
k = clip_icons(); x, y = clip_icon(); hold(x + 32, y + 20); drop(500, 600); ok(clip_icons() == k, "Clip locked: its icon stays")
x, y = clip_icon(); w(f"move {x + 1} {y + 30}"); w("down"); w("move 600 500"); time.sleep(.1); w("up"); time.sleep(.2); ok(clip_icons() == k, "Clip locked: not by its rim either")
before = dock(); grab("wmgpu"); drop(3 * 64 + 30); ok(dock() != before, "Clip locked: the dock can still be sorted"); before = dock()
again(); ok("cliplock true" in w("dump") and "docklock false" in w("dump") and clip_icons() == k, "the lock of the Clip survives a restart, the dock stays free")
# a state from before, with one lock for both
w.quit(); st = D / "WMState"; t = re.sub(r"Lock = \"?\w+\"?;", "", st.read_text()); assert "Lock" not in t; assert "  Dock = {" in t, t
st.write_text(t.replace("  Dock = {", "  Dock = { Lock = Yes;", 1)); w = WM(profile="release", home=home); w.wait(lambda: pos("wmclock"), what="restart"); time.sleep(1)
ok("docklock true" in w("dump") and "cliplock true" in w("dump"), "the former common lock holds both")
lock_clip(); ok("docklock true" in w("dump") and "cliplock false" in w("dump"), "then only the Clip is released")
again(); ok("docklock true" in w("dump") and "cliplock false" in w("dump"), "and stays so after a restart")
x, y = clip_icon(); hold(x + 32, y + 20); drop(500, 600); ok(not clip_icons(), "and its icon can be pulled away")
lock()
ok("docklock false" in w("dump"), "the dock is released too")
# restart
keep = dock(); w.quit(); w = WM(profile="release", home=home); w.wait(lambda: pos("wmgpu"), what="restart"); ok(dock() == keep, "the order survives a restart")
w.quit(); shutil.rmtree(home, ignore_errors=True); print(n, "ok")
