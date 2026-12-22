"""Stands in for pw-dump, wpctl and pw-metadata, by the name it is called with. State and log lie in $FAKE_PW."""
import json, os, pathlib, sys, time
D = pathlib.Path(os.environ["FAKE_PW"]); F = D / "state.json"; me, a = os.path.basename(sys.argv[0]), sys.argv[1:]
def node(i, cls, name, text, vol, **p):
    d = {"media.class": cls, "node.name": name, "object.serial": 1000 + i}; d.update({"application.name": text} if cls.startswith("Stream") else {"node.description": text})
    return {"id": i, "type": "PipeWire:Interface:Node", "info": {"props": d | p, "params": {"Props": [{"mute": False, "channelVolumes": [(vol / 100) ** 3] * 2}]}}}
def link(i, a, b): return {"id": i, "type": "PipeWire:Interface:Link", "info": {"output-node-id": a, "input-node-id": b}}
def first():
    meta = [{"subject": 0, "key": f"default.audio.{k}", "type": "Spa:String:JSON", "value": {"name": v}} for k, v in (("sink", "boxen"), ("source", "mikro"))]
    l = [{"id": 40, "type": "PipeWire:Interface:Metadata", "props": {"metadata.name": "default"}, "metadata": meta}, node(50, "Audio/Sink", "boxen", "Lautsprecher", 40), node(51, "Audio/Sink", "kopf", "Kopfhörer (Bluetooth)", 70), node(52, "Audio/Source", "mikro", "Mikrofon intern", 85), node(53, "Audio/Source", "usb", "USB-Headset", 60)]
    l += [node(60 + i, "Stream/Output/Audio", t, t, 100 - 10 * i, **{"media.name": "Musik"}) for i, t in enumerate(("Brave", "VLC", "Spiel", "Discord", "mpv", "Strawberry"))] + [link(80 + i, 60 + i, 50) for i in range(6)]
    return l + [node(70, "Stream/Input/Audio", "obs", "OBS", 100), link(90, 52, 70)]
def load(): return json.loads(F.read_text())
def save(l): t = F.with_suffix(".new"); t.write_text(json.dumps(l)); t.replace(F)
if not F.exists(): save(first())
if me == "pw-dump" and "--monitor" not in a:
    print(json.dumps([o for o in load() if not a[1:] or o["id"] == int(a[1])])); sys.exit()
if me == "pw-dump":
    old = {}
    while not (D / "stop").exists():
        new = {o["id"]: o for o in load()}; out = [o for i, o in new.items() if old.get(i) != o] + [{"id": i, "info": None} for i in old if i not in new]
        # Like the real one: after the first time only those entries that changed, and none for a deleted one
        out = [dict(o, metadata=[m for m in o["metadata"] if m not in old[40]["metadata"]]) if o["id"] == 40 and old else o for o in out]
        if out: print(json.dumps(out, indent=1), flush=True)
        old = new; time.sleep(.05)
    sys.exit(1)
with open(D / "log", "a") as f: print(me, *a, file=f)
l = load(); by = {o["id"]: o for o in l}; meta = by[40]["metadata"]
if me == "wpctl":
    i = int(a[1]); p = by[i]["info"]["params"]["Props"][0] if "params" in by[i]["info"] else {}
    if a[0] == "set-volume": p["channelVolumes"] = [(int(a[2][:-1]) / 100) ** 3] * 2
    if a[0] == "set-mute": p["mute"] = a[2] == "1"
    if a[0] == "set-default": n = by[i]["info"]["props"]; meta[0 if n["media.class"] == "Audio/Sink" else 1]["value"]["name"] = n["node.name"]
else:
    a = [x for x in a if x not in ("-n", "default")]; off = "-d" in a; i = int(a[1 if off else 0]); meta[:] = [m for m in meta if m["subject"] != i]; to = 50
    if not off: meta.append({"subject": i, "key": a[1], "type": a[3], "value": int(a[2])}); to = int(a[2]) - 1000
    by[20 + i]["info"]["input-node-id"] = to
save(l)
