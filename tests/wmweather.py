"""The weather dockapp against a made-up server, never the real one. Usage: python3 tests/wmweather.py PICTURE_DIR [part ...]"""
import http.server, json, sys, threading, urllib.parse
from concurrent.futures import ThreadPoolExecutor
from PIL import Image
from wmtest import *
OUT = pathlib.Path(sys.argv[1]); OUT.mkdir(exist_ok=True, parents=True)
SCENES = "clear fair overcast fog drizzle rain pour sleet snow blizzard thunder hail storm".split(); SIZES = "farm village town city metropolis".split()
TOWNS = [("Berlin", "Land Berlin", "Deutschland", 52.52437, 13.41053, 3426354), ("Berlin", "New Hampshire", "Vereinigte Staaten", 44.46867, -71.18508, 9367)]

class Part:
    """One session with its own server, so that the parts can run side by side"""
    def __init__(self, name, args="", place=None, code=71, temp=-5.4, lang="de_DE.UTF-8", more=""):
        self.name, self.asked, self.up, self.code, self.temp, self.n = name, [], True, code, temp, 0; me = self
        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a): pass
            def do_GET(self):
                u = urllib.parse.urlparse(self.path); q = {k: v[0] for k, v in urllib.parse.parse_qs(u.query).items()}; me.asked.append((u.path, q))
                if not me.up: return self.send_error(503)
                if u.path == "/v1/search": r = {"results": [dict(name=a, admin1=b, country=c, latitude=d, longitude=e, population=f) for a, b, c, d, e, f in TOWNS if a.lower() == q["name"].lower()]}
                else: r = {"current": dict(time="2026-12-23T23:45", temperature_2m=me.temp, apparent_temperature=-9.6, relative_humidity_2m=86, is_day=1, weather_code=me.code, wind_speed_10m=13.0), "daily": dict(time=[f"2026-12-{d}" for d in range(23, 28)], weather_code=[71, 0, 63, 95, 45], temperature_2m_max=[1.2, 3, 9, 12, 4], temperature_2m_min=[-6, -2, 1, 5, 0], precipitation_probability_max=[90, 0, 80, 70, None])}
                b = json.dumps(r).encode(); self.send_response(200); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
        self.srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H); threading.Thread(target=self.srv.serve_forever, daemon=True).start()
        home = pathlib.Path(tempfile.mkdtemp(prefix="wmtest-")); self.f = home / "GNUstep/Defaults/wmweather"; self.f.parent.mkdir(parents=True)
        if place or more: self.f.write_text("{" + (f'Place = "{place}";' if place else "") + more + "}")
        self.w = WM(profile="release", home=home, lang=lang, extra={"WMWEATHER_SERVER": f"http://127.0.0.1:{self.srv.server_port}", "no_proxy": "127.0.0.1"})
        time.sleep(.6); self.w(f"exec {self.w.bin}/wmweather {args}"); self.w.wait(self.pos, what="tile"); self.w("move 600 700"); time.sleep(.6)
    def ok(self, c, what):
        if not c: self.w(f"shot {OUT}/fehler-{self.name}.png")
        assert c, f"{self.name}: {what}\n" + "\n".join(self.w("dump")) + (self.w.tmp / "log").read_text()[-1500:]
        self.n += 1; print("ok", what, flush=True)
    def pos(self): return next(((1216, 64 * int(m[1])) for l in self.w("dump") if (m := re.match(r"dock (\d+) dockapp.wmweather ", l))), None)
    def pops(self): return [tuple(map(int, m.groups())) for l in self.w("dump") if (m := re.match(r"popup \S+ at (-?\d+),(-?\d+) (\d+)x(\d+)", l))]
    def shot(self, name): f = OUT / f"{self.name}-{name}.png"; self.w(f"shot {f}"); return Image.open(f).convert("RGB")
    def tile(self): x, y = self.pos(); return self.shot("t").crop((x, y, x + 64, y + 64))
    def screen(self): return self.tile().crop((4, 4, 60, 46)).tobytes()
    def digits(self): return self.tile().crop((4, 47, 60, 60)).tobytes()
    def click(self, b=1): x, y = self.pos(); self.w(f"click {x + 32} {y + 25} {b}")
    def keys(self, *k):
        for i in k: self.w(f"key {i}"); time.sleep(.06)
    def menu(self, *way, b=3):
        """Way: the row in each menu, counted from 0"""
        self.click(b); self.w.wait(self.pops, what="menu"); time.sleep(.25)
        for i, r in enumerate(way): self.keys(*(["Right"] if i else []), *["Down"] * (r if i else r + 1))
        time.sleep(.2); self.shot("menue" + "-".join(map(str, way))); self.keys("Return"); self.w.wait(lambda: not self.pops(), what="menu closed"); time.sleep(.3); self.w("move 600 700"); time.sleep(.3)
    def saved(self): return self.f.read_text() if self.f.exists() else ""
    def moves(self, t=1.2):
        a = self.screen(); end = time.time() + t
        while time.time() < end:
            time.sleep(.2)
            if self.screen() != a: return True
        return False
    def cpu(self, t=4):
        def of(p):
            try: return open(f"/proc/{p}/comm").read().strip() == "wmweather" and str(self.w.tmp) in open(f"/proc/{p}/environ", errors="replace").read()
            except OSError: return False
        p = next(p for p in filter(str.isdigit, os.listdir("/proc")) if of(p)); f = lambda: sum(map(int, open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[11:13])) / os.sysconf("SC_CLK_TCK")
        v = f(); time.sleep(t); return (f() - v) / t * 100
    def end(self): log = (self.w.tmp / "log").read_text(); self.w.quit(); self.srv.shutdown(); assert "panicked" not in log and "rotocol error" not in log, log[-2000:]; return self.n

def town():
    p = Part("ort"); w = p.w; p.tile().resize((384, 384), 0).save(OUT / "ort-leer.png")
    p.ok(not p.asked, "without a place nobody is asked"); p.menu(0)
    win = lambda: next((v for v in w.wins().values() if v["app"] == "wmweather"), None); w.wait(win, what="window"); time.sleep(.5); p.ok(True, "right button, first entry: the window for the place")
    p.keys(*"berlin", "Return"); w.wait(lambda: p.asked, what="search"); time.sleep(.5); p.shot("fenster"); p.ok(p.asked[0][1]["name"] == "berlin" and p.asked[0][1]["language"] == "de", "Return searches"); p.keys("Down", "Up", "Return"); w.wait(lambda: not win(), what="window closed"); p.ok('52.52437 13.41053 3426354 Berlin, Land Berlin, Deutschland' in p.saved(), "Return again takes the place with its inhabitants")
    w.wait(lambda: any(a == "/v1/forecast" for a, _ in p.asked), what="weather"); q = p.asked[-1][1]; p.ok((q["latitude"], q["longitude"]) == ("52.52", "13.41"), "only the rounded position is sent"); time.sleep(.6); p.tile().resize((384, 384), 0).save(OUT / "ort-berlin.png")
    p.click(); w.wait(p.pops, what="forecast"); time.sleep(.4); x, y, a, h = p.pops()[0]; p.shot("tage").crop((x, y, x + a, y + h)).save(OUT / "ort-tage-nah.png"); p.ok(x >= 0 and y >= 0 and x + a <= 1216 and y + h <= 800, f"a click unfolds the next days ({a}x{h})"); p.keys("Escape"); w.wait(lambda: not p.pops(), what="folded"); p.ok(True, "Escape folds it")
    p.menu(0, b=2); w.wait(win, what="window"); time.sleep(.5); p.keys(*"zzz", "Return"); time.sleep(.8); p.shot("nichts"); p.ok(p.asked[-1][1].get("name") == "zzz", "typing replaces the old name"); p.keys("Return", "Escape"); w.wait(lambda: not win(), what="closed"); p.ok("Berlin" in p.saved(), "nothing found, nothing changed"); return p.end()

def settings():
    p = Part("menue", place="48.1 11.5 3000 Dorf, Bayern"); a = p.digits(); p.ok(p.moves(), "the picture moves"); n = len(p.asked); p.menu(1); p.w.wait(lambda: len(p.asked) > n, what="update"); p.ok(True, "the menu updates now")
    p.menu(4); p.ok("Fahrenheit = YES" in p.saved() and p.digits() != a, "Fahrenheit"); p.menu(4); p.ok("Fahrenheit = NO" in p.saved() and p.digits() == a and "Dorf" in p.saved(), "and back, the place stays")
    v = p.cpu(); p.ok(v < 6, f"moving takes {v:.1f} % of one core"); p.menu(5); p.ok("Animation = NO" in p.saved() and not p.moves(), "the animation can be switched off"); v = p.cpu(); p.ok(v < .6, f"then it rests ({v:.1f} %)"); return p.end()

def tests():
    p = Part("test", place="48.1 11.5 3000 Dorf, Bayern", more="Animation = NO;"); real, d = p.screen(), p.digits(); p.menu(3, 2); a = p.screen(); test = p.digits(); p.ok(a != real and test != d, "a test shows TEST instead of the temperature")
    x, y = p.pos(); seen = {a}
    for _ in range(12): p.w(f"move {x + 30} {y + 30}"); p.w("wheel 1"); time.sleep(.15); p.w("move 600 700"); seen.add(p.screen())
    p.ok(len(seen) == 13, "the wheel goes through all 13"); p.w(f"move {x + 30} {y + 30}"); p.w("wheel 1"); p.w("move 600 700"); time.sleep(.2); p.ok(p.screen() == a, "and round"); p.menu(3, 15); p.ok(p.screen() != a, "at night"); p.menu(3, 1); one = p.screen(); time.sleep(6.6); p.ok(p.screen() != one, "one after another"); p.menu(3, 0); p.ok(p.screen() == real and p.digits() == d, "back to the real weather")
    s = {real}
    for i in range(1, 6): p.menu(2, i); s.add(p.screen())
    p.ok(len(s) == 5, "five sizes; one of them is that of the village"); p.menu(2, 0); p.ok(p.screen() == real and "Size" not in p.saved(), "and as it was; nothing of this is saved"); return p.end()

def offline():
    p = Part("offline", place="48.1 11.5 3000 Dorf, Bayern", temp=31, lang="en_US.UTF-8"); hot = p.digits(); p.up = False; p.menu(1); time.sleep(.5); p.ok(p.digits() == hot, "the last weather stays when the server is away"); p.end(); m = p.n
    p = Part("offline2", place="kaputt", code=0); p.ok(not p.asked, "an unreadable place is none"); p.end(); m += p.n
    p = Part("offline3", place="-33.8 151.2 0 Farm"); p.up = False; p.menu(1); p.end()
    return m

def look(k):
    """Every scene as a picture, by day and by night, a quarter of them"""
    for i, s in list(enumerate(SCENES))[k::4]:
        p = Part(f"bild-{s}", f"--scene {s} --size {SIZES[i % 5]}" + (" --night" if i % 2 else "")); assert p.moves(3), s; p.tile().resize((256, 256), 0).save(OUT / f"szene-{s}.png"); p.end()
    print("ok", "pictures", k, flush=True); return 1

PARTS = {"town": town, "settings": settings, "tests": tests, "offline": offline, **{f"look{k}": (lambda k=k: look(k)) for k in range(4)}}
with ThreadPoolExecutor(8) as ex: r = [ex.submit(PARTS[k]) for k in sys.argv[2:] or PARTS]
print(sum(f.result() for f in r), "passed")
