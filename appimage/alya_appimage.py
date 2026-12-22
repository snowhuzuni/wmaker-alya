"""AppImages verwalten: ins Menü aufnehmen, von GitHub holen, aktualisieren, entfernen.

Ohne root und ohne Portage, damit es auf jeder Distro läuft. Die Datei kommt nach ~/Applications, dazu ein Eintrag in
~/.local/share/applications. Den lesen alle Starter (Noctalia, Window Maker Alya, KDE, fuzzel …).
Vorbild für den Ablauf: AppImage-Seite des CachyOS Package Installers; der Code hier ist eigener.
"""
import contextlib
import fcntl
import fnmatch
import glob
import hashlib
import json
import os
import platform
import re
import shutil
import struct
import subprocess
import tempfile
import urllib.error
import urllib.parse
import urllib.request

EN = not (os.environ.get("LC_ALL") or os.environ.get("LC_MESSAGES") or os.environ.get("LANG") or "").startswith("de")
PREFIX = "alya-appimage-"
MACHINES = {"x86_64": 62, "aarch64": 183}
OTHER_ARCH = {"x86_64": r"aarch64|arm64|armv?\d|armhf|i[3-6]86|x86(?![_-]?64)|ia32|riscv", "aarch64": r"x86[_-]?64|amd64|x64|i[3-6]86|armhf|armv[67]|riscv"}
KEEP = re.compile(r"(Name|GenericName|Comment|Keywords)(\[[\w@.-]+\])?|Categories|MimeType|StartupWMClass|StartupNotify|Terminal|"
                  r"PrefersNonDefaultGPU|X-KDE-RunOnDiscreteGpu")


def L(de, en):
    return en if EN else de


def set_lang(lang):
    global EN
    EN = lang == "en"


class Error(Exception):
    """Für Menschen gedachte Meldung."""


class Choice(Error):
    """Die Veröffentlichung hat mehrere passende Dateien; .assets nennt sie."""

    def __init__(self, release, assets):
        super().__init__(L("Mehrere AppImages zur Auswahl: ", "Several AppImages to choose from: ") + ", ".join(a["name"] for a in assets))
        self.release, self.assets = release, assets


class Exists(Error):
    """Ein AppImage dieses Namens gibt es schon; add(…, replace=True) ersetzt es."""


def home_dir():
    return os.path.join(os.path.expanduser("~"), "Applications")


def data_home():
    return os.environ.get("XDG_DATA_HOME") or os.path.expanduser("~/.local/share")


def entry_dir():
    return os.path.join(data_home(), "applications")


def icon_dir():
    return os.path.join(data_home(), "icons", "alya-appimages")


@contextlib.contextmanager
def locked():
    """Nur ein Fenster oder Terminal ändert gleichzeitig etwas."""
    for d in (home_dir(), entry_dir(), icon_dir()):
        try:
            os.makedirs(d, exist_ok=True)
        except OSError as e:
            raise Error(L("Ordner lässt sich nicht anlegen: %s", "Could not create the folder: %s") % e) from e
    with open(os.path.join(icon_dir(), ".lock"), "w") as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as e:
            raise Error(L("Gerade wird schon ein AppImage bearbeitet. Danach noch einmal versuchen.", "Another AppImage is being worked on. Try again afterwards.")) from e
        yield


# ---------------------------------------------------------------------------
# In die Datei schauen
# ---------------------------------------------------------------------------


def elf_info(path):
    """(Beginn des Dateisystems im AppImage, Update-Angabe). Error, wenn es keins für diesen Rechner ist."""
    bad = Error(L("%s ist kein AppImage.", "%s is not an AppImage.") % os.path.basename(path))
    try:
        size = os.path.getsize(path)
        with open(path, "rb") as f:
            h = f.read(64)
            if len(h) < 64 or h[:4] != b"\x7fELF":
                raise bad
            if h[8:11] == b"AI\x01":
                raise Error(L("Das ist ein AppImage im uralten Typ 1, der wird nicht unterstützt.", "This is a very old type 1 AppImage, which is not supported."))
            want = MACHINES.get(platform.machine())
            if h[4] != 2 or h[5] != 1 or want and struct.unpack_from("<H", h, 18)[0] != want:
                raise Error(L("Das AppImage ist für einen anderen Rechnertyp gebaut.", "The AppImage is built for another kind of computer."))
            shoff = struct.unpack_from("<Q", h, 40)[0]
            entsize, num, names = struct.unpack_from("<HHH", h, 58)
            off = shoff + entsize * num
            if entsize != 64 or not num or names >= num or off >= size:
                raise bad
            f.seek(shoff)
            heads = [struct.unpack("<IIQQQQIIQQ", f.read(64)) for _ in range(num)]
            f.seek(heads[names][4])
            table = f.read(min(heads[names][5], 1 << 16))
            update = ""
            for s in heads:
                if table[s[0]:].split(b"\0", 1)[0] == b".upd_info" and s[1] != 8:
                    f.seek(s[4])
                    update = f.read(min(s[5], 4096)).split(b"\0", 1)[0].decode("utf-8", "replace").strip()
            f.seek(off)
            if h[8:11] != b"AI\x02" and f.read(4) not in (b"hsqs", b"DWAR"):
                raise bad
    except (OSError, struct.error) as e:
        raise Error(str(e) if isinstance(e, OSError) else str(bad)) from e
    return off, update


def is_appimage(path):
    try:
        elf_info(path)
        return True
    except Error:
        return False


def libfuse2():
    return any(glob.glob(d + "/libfuse.so.2*") for d in ("/usr/lib64", "/usr/lib", "/lib64", "/lib", "/usr/lib/x86_64-linux-gnu", "/usr/lib/aarch64-linux-gnu"))


def missing_fuse(path=None):
    """Was zum Starten fehlt, sonst ''. Neuere AppImages bringen libfuse selbst mit und brauchen nur fusermount."""
    need = True
    if path:
        try:
            with open(path, "rb") as f:
                need = b"libfuse.so.2" in f.read(min(elf_info(path)[0], 8 << 20))
        except (Error, OSError):
            return ""
    if need and not libfuse2():
        return "libfuse.so.2"
    return "" if shutil.which("fusermount3") or shutil.which("fusermount") else "fusermount"


def fuse_command():
    for tool, cmd in (("emerge", "emerge --ask --noreplace sys-fs/fuse:0"), ("pacman", "pacman -S --needed fuse2"), ("dnf", "dnf install fuse-libs fuse"),
                      ("apt-get", "apt-get install libfuse2t64 || apt-get install libfuse2")):
        if shutil.which(tool):
            return ("doas " if shutil.which("doas") and not shutil.which("sudo") else "sudo ") + cmd
    return ""


def fuse_text(what):
    cmd = fuse_command()
    return L("Zum Starten fehlt auf diesem System %s.", "This system lacks %s, which is needed to start it.") % what + ("\n" + L("Nachinstallieren: ", "Install it: ") + cmd if cmd else "")


class Content:
    """Holt einzelne Dateien aus dem AppImage, mit unsquashfs oder sonst mit dessen eigener Entpackfunktion."""

    def __init__(self, path, offset, tmp):
        self.path, self.offset, self.tmp = os.path.abspath(path), offset, tmp
        self.root = os.path.join(tmp, "squashfs-root")
        with open(path, "rb") as f:
            f.seek(offset)
            self.squash = f.read(4) == b"hsqs" and shutil.which("unsquashfs")

    def fetch(self, *patterns):
        if self.squash:
            self.call(["unsquashfs", "-no-progress", "-no-xattrs", "-f", "-o", str(self.offset), "-d", self.root, self.path, *patterns])
            if os.path.isdir(self.root) and os.listdir(self.root):
                return
            self.squash = None      # z. B. ohne zstd gebaut: dann die eigene Entpackfunktion
        for p in patterns:
            self.call([self.path, "--appimage-extract", p])

    def call(self, cmd):
        env = {k: v for k, v in os.environ.items() if not k.startswith("APPIMAGE")}
        try:
            # Rückgabewert egal: ein Muster ohne Treffer gilt manchen Fassungen als Fehler
            # ulimit: ein präpariertes AppImage soll nicht die Platte füllen (je nach Shell 512 MB oder 1 GB je Datei)
            subprocess.run(["sh", "-c", 'ulimit -f 1048576; exec "$@"', "sh", *cmd], cwd=self.tmp, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=120)
        except (OSError, subprocess.TimeoutExpired) as e:
            raise Error(L("Das AppImage lässt sich nicht lesen. Vielleicht ist es beschädigt.", "The AppImage could not be read. It may be damaged.")) from e

    def file(self, rel, depth=0):
        """Echter Pfad einer Datei; folgt Verweisen, aber nie aus dem AppImage hinaus."""
        rel = os.path.normpath(rel.lstrip("/"))
        p = os.path.join(self.root, rel)
        if rel.startswith("..") or depth > 8:
            return None
        if not os.path.lexists(p):
            self.fetch(glob.escape(rel))
        if os.path.islink(p):
            t = os.readlink(p)
            return self.file(t if t.startswith("/") else os.path.join(os.path.dirname(rel), t), depth + 1)
        if not os.path.isfile(p):
            return None
        real = os.path.realpath(p)
        return real if real.startswith(os.path.realpath(self.root) + os.sep) else None


def parse_entry(text):
    """Schlüssel aus [Desktop Entry]."""
    out, here = {}, False
    for l in text.splitlines():
        l = l.strip()
        if l.startswith("["):
            here = l == "[Desktop Entry]"
        elif here and "=" in l and not l.startswith("#"):
            k, v = l.split("=", 1)
            out.setdefault(k.strip(), v.strip())
    return out


def read_text(path, limit=1 << 20):
    with open(path, "rb") as f:
        return f.read(limit).decode("utf-8", "replace")


def picture(path):
    """(Endung, Güte) eines Symbols nach dem Inhalt, None bei allem, was die Starter nicht zeichnen."""
    with open(path, "rb") as f:
        h = f.read(4096)
    if h[:8] == b"\x89PNG\r\n\x1a\n":
        w = struct.unpack_from(">I", h, 16)[0]
        return "png", w if w <= 512 else 400      # riesige Bilder kosten nur Speicher
    if b"<svg" in h or h.lstrip().startswith(b"<?xml"):
        return "svg", 450
    return None


def inspect(path):
    """Name, Eintrag, Symbol und Herkunft eines AppImages. Das Symbol steht als Bytes drin."""
    offset, update = elf_info(path)
    with tempfile.TemporaryDirectory(prefix="alya-appimage-") as tmp:
        if not os.access(path, os.X_OK):
            # Die eigene Entpackfunktion braucht das Ausführrecht; die Datei des Nutzers bleibt, wie sie ist
            copy = os.path.join(tmp, "app")
            shutil.copyfile(path, copy)
            os.chmod(copy, 0o700)
            path = copy
        c = Content(path, offset, tmp)
        c.fetch("*.desktop")
        names = sorted(fnmatch.filter(os.listdir(c.root) if os.path.isdir(c.root) else [], "*.desktop"))
        entry, inner = {}, ""
        for n in names:
            f = c.file(n)
            e = parse_entry(read_text(f)) if f else {}
            if e.get("Name") and e.get("Type", "Application") == "Application":
                entry, inner = e, n[:-8]
                break
        if not entry:
            raise Error(L("Im AppImage steckt kein Programmeintrag, daraus lässt sich kein Menüeintrag machen.", "The AppImage does not describe an application (no menu entry inside)."))
        icon, name = None, os.path.basename(entry.get("Icon", ""))
        tries = [".DirIcon"]
        if name:
            stem = re.sub(r"\.(png|svg|xpm)$", "", name)
            sizes = "usr/share/icons/hicolor/*/apps/%s.*" % glob.escape(stem)
            c.fetch(sizes)
            tries += [stem + ".svg", stem + ".png"] + [os.path.relpath(f, c.root) for f in glob.glob(os.path.join(glob.escape(c.root), sizes))]
        best = -1
        for t in tries:
            f = c.file(t)
            kind = picture(f) if f and os.path.getsize(f) < 16 << 20 else None
            if kind and kind[1] > best:
                best = kind[1]
                with open(f, "rb") as fh:
                    icon = (kind[0], fh.read())
        return {"name": entry["Name"], "entry": entry, "inner": inner, "icon": icon, "version": entry.get("X-AppImage-Version", ""),
                "github": source_of(update)}


def source_of(update):
    """»gh-releases-zsync|besitzer|projekt|…« aus dem AppImage → »besitzer/projekt«"""
    p = update.split("|")
    return "%s/%s" % (p[1], p[2]) if len(p) >= 5 and p[0] == "gh-releases-zsync" and valid_source("%s/%s" % (p[1], p[2])) else ""


# ---------------------------------------------------------------------------
# Bestand
# ---------------------------------------------------------------------------


def exec_quote(path):
    """Pfad für die Exec-Zeile nach der Desktop-Entry-Spezifikation."""
    path = path.replace("%", "%%")
    if re.fullmatch(r"[\w/.+:@,%-]+", path):
        return path
    return '"%s"' % re.sub(r'([\\"`$])', r"\\\1", path).replace("\\", "\\\\")


def slug_of(name):
    s = name.translate(str.maketrans({"ä": "ae", "ö": "oe", "ü": "ue", "Ä": "Ae", "Ö": "Oe", "Ü": "Ue", "ß": "ss"}))
    return re.sub(r"[^A-Za-z0-9._+]+", "-", s).strip("-.")[:60] or "AppImage"


def items():
    """Die verwalteten AppImages, nach Namen."""
    out = []
    for f in glob.glob(os.path.join(glob.escape(entry_dir()), PREFIX + "*.desktop")):
        try:
            e = parse_entry(read_text(f))
        except OSError:
            continue
        path = e.get("X-Alya-AppImage", "").replace("\\\\", "\\")
        if path:
            name = e.get("Name", "?") if EN else e.get("Name[de]") or e.get("Name", "?")
            out.append({"id": os.path.basename(f)[len(PREFIX):-8], "file": f, "name": name, "path": path, "icon": e.get("Icon", ""), "version": e.get("X-Alya-Version", ""),
                        "github": e.get("X-Alya-GitHub", ""), "tag": e.get("X-Alya-Tag", ""), "asset": e.get("X-Alya-Asset", ""),
                        "desc": (not EN and e.get("Comment[de]")) or e.get("Comment", ""), "there": os.path.isfile(path),
                        "size": os.path.getsize(path) if os.path.isfile(path) else 0})
    return sorted(out, key=lambda i: i["name"].lower())


def find(word):
    all_ = items()
    hits = [i for i in all_ if word.lower() in (i["id"].lower(), i["name"].lower())] or [i for i in all_ if word.lower() in i["name"].lower()]
    if len(hits) != 1:
        raise Error((L("»%s« ist mehrdeutig: ", "\"%s\" is ambiguous: ") % word + ", ".join(i["name"] for i in hits)) if hits
                    else L("Kein AppImage »%s« im Menü. Alle zeigen: list", "No AppImage \"%s\" in the menu. Show all: list") % word)
    return hits[0]


def strays():
    """AppImages in ~/Applications, die noch keinen Eintrag haben."""
    known = {os.path.realpath(i["path"]) for i in items()}
    used = set()            # auch fremde Einträge zählen, z. B. selbst geschriebene
    for f in glob.glob(os.path.join(glob.escape(entry_dir()), "*.desktop")):
        with contextlib.suppress(OSError):
            used.add(parse_entry(read_text(f)).get("Exec", ""))
    out = []
    for p in sorted(glob.glob(os.path.join(glob.escape(home_dir()), "*"))):
        if os.path.isfile(p) and os.path.realpath(p) not in known and is_appimage(p) and not any(p in u for u in used):
            out.append(p)
    return out


def _write(path, data):
    fd, tmp = tempfile.mkstemp(dir=os.path.dirname(path), prefix=".alya-")
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(data)
        os.chmod(tmp, 0o644)
        os.replace(tmp, path)
    except BaseException:
        os.unlink(tmp)
        raise


def _refresh():
    if shutil.which("update-desktop-database"):
        subprocess.run(["update-desktop-database", "-q", entry_dir()], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)


def _drop_icons(ident):
    for e in ("png", "svg"):
        with contextlib.suppress(FileNotFoundError):
            os.unlink(os.path.join(icon_dir(), "%s.%s" % (ident, e)))


def _entry(ident, path, info, source):
    e, icon = info["entry"], "application-x-executable"
    _drop_icons(ident)
    if info["icon"]:
        icon = os.path.join(icon_dir(), "%s.%s" % (ident, info["icon"][0]))
        _write(icon, info["icon"][1])
    # Alles hinter dem Programmnamen (Optionen, %U) bleibt, der Programmname wird das AppImage
    m = re.match(r'\s*(?:"(?:[^"\\]|\\.)*"|\S+)\s*(.*)', re.sub(r"^env(\s+\w+=\S*)+\s+", "", e.get("Exec", "")))
    lines = ["[Desktop Entry]", "Type=Application"] + ["%s=%s" % (k, v) for k, v in e.items() if KEEP.fullmatch(k)]
    if "StartupWMClass" not in e:
        lines.append("StartupWMClass=" + info["inner"])     # sonst finden Docks das Symbol zum Fenster nicht
    lines += ["Exec=" + (exec_quote(path) + " " + (m.group(1) if m else "")).strip(), "TryExec=" + path.replace("\\", "\\\\"), "Icon=" + icon,
              "X-Alya-AppImage=" + path.replace("\\", "\\\\"), "X-Alya-Version=" + (info["version"] or source.get("tag", "")),
              "X-Alya-GitHub=" + (source.get("github") or info["github"]), "X-Alya-Tag=" + source.get("tag", ""), "X-Alya-Asset=" + source.get("asset", "")]
    _write(os.path.join(entry_dir(), PREFIX + ident + ".desktop"), ("\n".join(lines) + "\n").encode())
    _refresh()


def _copy(src, dst, progress):
    total, done = os.path.getsize(src), 0
    with open(src, "rb") as a, open(dst, "wb") as b:
        while chunk := a.read(4 << 20):
            b.write(chunk)
            done += len(chunk)
            if progress:
                progress(done, total)


def add(path, source=None, progress=None, replace=False):
    """Nimmt ein AppImage auf. Die Datei wird nach ~/Applications kopiert, das Original bleibt liegen."""
    path = os.path.realpath(os.path.expanduser(path))
    if not os.path.isfile(path):
        raise Error(L("Datei nicht gefunden: ", "File not found: ") + path)
    with locked():
        return _add(path, source or {}, progress, replace)


def _add(path, source, progress, replace, move=False):
    info = inspect(path)
    ident = slug_of(info["name"])
    old = next((i for i in items() if i["id"].lower() == ident.lower()), None)
    inside = os.path.dirname(path) == os.path.realpath(home_dir()) and not move
    if old and not replace and not (inside and os.path.realpath(old["path"]) == path):
        raise Exists(L("%s ist schon im Menü.", "%s is in the menu already.") % old["name"])
    if old:
        ident = old["id"]
    target = path if inside else old["path"] if old else os.path.join(home_dir(), ident + ".AppImage")
    if not inside:
        n = 2
        while not old and os.path.exists(target):       # eine fremde Datei nie überschreiben
            target = os.path.join(home_dir(), "%s-%d.AppImage" % (ident, n))
            n += 1
        # Erst daneben, dann umbenennen: Ein laufendes Programm und das Original nehmen keinen Schaden
        tmp = path if move else os.path.join(home_dir(), ".%s.part" % ident)
        try:
            if not move:
                free = shutil.disk_usage(home_dir()).free
                if os.path.getsize(path) > free:
                    raise Error(L("Zu wenig Platz in ", "Not enough space in ") + home_dir())
                _copy(path, tmp, progress)
            os.chmod(tmp, 0o755)
            os.replace(tmp, target)
        except OSError as e:
            raise Error(L("Kopieren nach %s ging nicht: %s", "Could not copy to %s: %s") % (home_dir(), e)) from e
        finally:
            with contextlib.suppress(OSError):
                os.unlink(tmp)
    elif not os.access(target, os.X_OK):
        os.chmod(target, 0o755)
    try:
        _entry(ident, target, info, source)
    except OSError as e:
        raise Error(L("Der Menüeintrag ließ sich nicht schreiben: ", "Could not write the menu entry: ") + str(e)) from e
    return next(i for i in items() if i["id"] == ident)


def remove(item):
    """Löscht Datei, Eintrag und Symbol. Einstellungen des Programms bleiben."""
    with locked():
        for f in (item["file"], item["path"] if os.path.dirname(os.path.realpath(item["path"])) == os.path.realpath(home_dir()) else None):
            if f:
                with contextlib.suppress(FileNotFoundError):
                    os.unlink(f)
        _drop_icons(item["id"])
        _refresh()


# ---------------------------------------------------------------------------
# GitHub
# ---------------------------------------------------------------------------


def valid_source(s):
    return bool(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9._-]+", s)) and s.split("/")[1] not in (".", "..")


def parse_source(text):
    """Link oder »besitzer/projekt« → »besitzer/projekt«"""
    t = text.strip()
    if "://" in t or t.lower().startswith(("github.com/", "www.github.com/")):
        u = urllib.parse.urlsplit(t if "://" in t else "https://" + t)
        t = "/".join(u.path.strip("/").split("/")[:2]) if (u.hostname or "").lower() in ("github.com", "www.github.com") else ""
    t = t.removesuffix(".git")
    if not valid_source(t):
        raise Error(L("Das ist kein GitHub-Projekt. Richtig wäre z. B. https://github.com/besitzer/projekt", "This is not a project on GitHub. One looks like https://github.com/owner/project"))
    return t


def _open(url, accept="*/*"):
    if not url.startswith("https://"):
        raise Error(L("Nur https-Adressen: ", "Only https addresses: ") + url)
    return urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "alya-appimage", "Accept": accept}), timeout=30)


def release(source):
    """Neueste Veröffentlichung; gibt es keine fertige, die neueste Vorabversion."""
    base = "https://api.github.com/repos/%s/releases" % source
    for url in (base + "/latest", base + "?per_page=10"):
        try:
            with _open(url, "application/vnd.github+json") as r:
                data = json.loads(r.read(8 << 20))
        except urllib.error.HTTPError as e:
            if e.code == 404 and url.endswith("/latest"):
                continue
            if e.code in (403, 429):
                raise Error(L("GitHub beantwortet nur eine begrenzte Zahl Anfragen pro Stunde, die ist erreicht. Später noch einmal.",
                              "GitHub answers only a limited number of requests per hour, and that limit is reached. Try again later.")) from e
            raise Error(L("Das Projekt %s gibt es nicht auf GitHub (oder es ist privat).", "There is no project %s on GitHub (or it is private).") % source if e.code == 404 else "GitHub: %s" % e) from e
        except (OSError, ValueError) as e:
            raise Error(L("GitHub ist nicht erreichbar: ", "GitHub could not be reached: ") + str(getattr(e, "reason", e))) from e
        data = next((d for d in data if not d.get("draft")), None) if isinstance(data, list) else data
        if data:
            return {"github": source, "tag": data.get("tag_name") or "", "assets": data.get("assets") or []}
    raise Error(L("%s hat noch nichts veröffentlicht.", "%s has not published a release.") % source)


def _shape(name):
    return re.sub(r"[\d.]+", "#", name.lower())


def pick(rel, before=""):
    """Die passende Datei einer Veröffentlichung; Choice, wenn mehrere in Frage kommen."""
    other = re.compile(r"(?:^|[^a-z0-9])(?:%s)(?:[^a-z0-9]|$)" % OTHER_ARCH.get(platform.machine(), "$^"), re.I)
    fits = [a for a in rel["assets"] if a["name"].lower().endswith(".appimage") and not other.search(a["name"])]
    if not fits:
        raise Error(L("Die neueste Version von %s (%s) hat kein AppImage für diesen Rechner.", "The newest release of %s (%s) has no AppImage for this computer.") % (rel["github"], rel["tag"]))
    same = [a for a in fits if before and (a["name"] == before or _shape(a["name"]) == _shape(before))]
    if len(same) == 1:
        return same[0]
    if len(fits) > 1:
        raise Choice(rel, fits)
    return fits[0]


def _download(asset, progress, stop):
    """Lädt nach ~/Applications und prüft Größe und, wo GitHub sie nennt, die Prüfsumme."""
    size = asset.get("size") or 0
    if size > shutil.disk_usage(home_dir()).free:
        raise Error(L("Zu wenig Platz in ", "Not enough space in ") + home_dir())
    fd, tmp = tempfile.mkstemp(dir=home_dir(), prefix=".alya-", suffix=".part")
    try:
        os.chmod(tmp, 0o700)        # inspect() braucht ohne unsquashfs das Ausführrecht
        digest, done = hashlib.sha256(), 0
        with os.fdopen(fd, "wb") as out, _open(asset["browser_download_url"], "application/octet-stream") as r:
            while chunk := r.read(256 << 10):
                if stop and stop():
                    raise Error(L("Abgebrochen.", "Cancelled."))
                out.write(chunk)
                digest.update(chunk)
                done += len(chunk)
                if progress:
                    progress(done, size)
        want = (asset.get("digest") or "").removeprefix("sha256:")
        if size and done != size or want and want != digest.hexdigest():
            raise Error(L("Die geladene Datei stimmt nicht mit der Angabe von GitHub überein und wurde verworfen.", "The downloaded file does not match what GitHub lists, so it was discarded."))
        return tmp
    except (OSError, urllib.error.URLError) as e:
        os.unlink(tmp)
        raise Error(L("Laden ging nicht: ", "Download failed: ") + str(getattr(e, "reason", e))) from e
    except BaseException:
        os.unlink(tmp)
        raise


def add_github(text, asset=None, rel=None, progress=None, stop=None, replace=False):
    """Neueste Version eines GitHub-Projekts. asset/rel aus einer früheren Choice."""
    rel = rel or release(parse_source(text))
    asset = asset or pick(rel)
    with locked():
        tmp = _download(asset, progress, stop)
        try:
            return _add(tmp, {"github": rel["github"], "tag": rel["tag"], "asset": asset["name"]}, None, replace, move=True)
        finally:
            with contextlib.suppress(OSError):
                os.unlink(tmp)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(4 << 20):
            h.update(chunk)
    return h.hexdigest()


def check(item):
    """Neuere Version? Dict für update(), sonst None. Ohne GitHub-Herkunft gibt es keine Updates."""
    if not item["github"] or not item["there"]:
        return None
    rel = release(item["github"])
    asset = pick(rel, item["asset"] or os.path.basename(item["path"]))
    want = (asset.get("digest") or "").removeprefix("sha256:")
    if want:            # der Inhalt sagt es sicher, auch bei Namen wie »continuous«
        if want == sha256(item["path"]):
            return None
    elif item["tag"] == rel["tag"] if item["tag"] else asset.get("size") == item["size"]:
        return None
    return {"rel": rel, "asset": asset, "tag": rel["tag"]}


def update(item, offer, progress=None, stop=None):
    with locked():
        tmp = _download(offer["asset"], progress, stop)
        try:
            info = inspect(tmp)
            os.chmod(tmp, 0o755)
            os.replace(tmp, item["path"])       # gleicher Pfad: Dock-Einträge bleiben gültig
        finally:
            with contextlib.suppress(OSError):
                os.unlink(tmp)
        info["version"] = info["version"] or offer["tag"]
        _entry(item["id"], item["path"], info, {"github": item["github"], "tag": offer["tag"], "asset": offer["asset"]["name"]})
    return next(i for i in items() if i["id"] == item["id"])


def human(n):
    return "%.0f MiB" % (n / 1048576) if n >= 10 << 20 else "%.1f MiB" % (n / 1048576)
