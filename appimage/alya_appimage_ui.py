"""Die AppImage-Seite. Das Alya Package Tool zeigt sie in seinem Fenster, anderswo hat sie ein eigenes (main)."""
import concurrent.futures
import os

import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, Gio, GLib, Gtk, Pango  # noqa: E402

import alya_appimage as ai  # noqa: E402
from alya_appimage import L  # noqa: E402

V, H, CENTER = Gtk.Orientation.VERTICAL, Gtk.Orientation.HORIZONTAL, Gtk.Align.CENTER

# Nur fürs eigene Fenster; im Alya Package Tool gilt dessen Stil mit denselben Klassen
CSS = """
window { background: #0c0b0a; color: #f5f2ee; }
window label { font-family: "Iosevka Nerd Font", "Iosevka", monospace; }
headerbar { background: #141210; color: #f5f2ee; box-shadow: none; }
label.h1 { font-size: 1.5em; font-weight: 800; } label.name { font-weight: 700; }
label.dim { color: #a89f96; } label.small { font-size: 0.87em; } label.warn { color: #fbbf24; }
label.tag { font-size: 0.87em; padding: 0 7px; border: 1px solid #f97316; border-radius: 3px; color: #f97316; }
.rows, .drop { background: #141210; border: 1px solid #2a2522; border-radius: 4px; }
.drop { border-style: dashed; } .drop.over { border-color: #f97316; }
.row { padding: 8px 14px; border-bottom: 1px solid #2a2522; } .row:last-child { border-bottom: none; }
.note { background: #141210; border-left: 3px solid #fbbf24; padding: 10px 14px; } .note.danger { border-left-color: #f87171; }
button { background: #1c1917; color: #f5f2ee; border: 1px solid #433b35; border-radius: 4px; box-shadow: none; }
button.primary { background: #f97316; color: #0c0b0a; } button.remove { color: #f87171; }
entry { background: #141210; color: #f5f2ee; border: 1px solid #433b35; border-radius: 4px; }
"""


def label(text, css="", wrap=False, **kw):
    w = Gtk.Label(label=text, xalign=0, wrap=wrap, css_classes=css.split(), **kw)
    if wrap:
        w.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
    else:
        w.set_ellipsize(Pango.EllipsizeMode.END)
    return w


def button(text, fn, css=""):
    b = Gtk.Button(label=text, valign=CENTER, css_classes=css.split())
    b.connect("clicked", lambda *_a: fn())
    return b


def box(o, *kids, spacing=0, css="", **kw):
    b = Gtk.Box(orientation=o, spacing=spacing, css_classes=css.split(), **kw)
    for k in kids:
        if k is not None:
            b.append(k)
    return b


def clear(w):
    while w.get_first_child():
        w.remove(w.get_first_child())


class Panel(Gtk.Box):
    """Ablegen, auswählen, GitHub; darunter die Liste. Rückfragen und Fortschritt stehen oben auf der Seite."""

    def __init__(self, on_count=None):
        super().__init__(orientation=V, spacing=14)
        self.on_count, self.offers, self.job, self.stopped = on_count, {}, False, False
        self.pool = concurrent.futures.ThreadPoolExecutor(1)
        self.drop = box(V, label(L("AppImage hier ablegen", "Drop an AppImage here"), "name", halign=CENTER),
                        label(L("oder eine Datei wählen. Sie wird nach ~/Applications kopiert und steht danach in jedem Starter.",
                                "or choose a file. It is copied to ~/Applications and then shows up in every launcher."), "dim small", wrap=True, justify=Gtk.Justification.CENTER, halign=CENTER),
                        button(L("Datei wählen", "Choose file"), self.choose), spacing=8, css="drop card")
        self.drop.get_last_child().set_halign(CENTER)
        for c in (self.drop.get_first_child(), self.drop.get_last_child()):
            c.set_margin_top(14 if c is self.drop.get_first_child() else 0)
            c.set_margin_bottom(14 if c is self.drop.get_last_child() else 0)
        t = Gtk.DropTarget.new(Gdk.FileList, Gdk.DragAction.COPY)
        t.connect("drop", self.on_drop)
        t.connect("enter", lambda *_a: self.drop.add_css_class("over") or Gdk.DragAction.COPY)
        t.connect("leave", lambda *_a: self.drop.remove_css_class("over"))
        self.add_controller(t)
        self.link = Gtk.Entry(placeholder_text=L("GitHub-Projekt, z. B. https://github.com/besitzer/projekt", "GitHub project, e.g. https://github.com/owner/project"), hexpand=True)
        self.link.connect("activate", lambda *_a: self.from_github())
        self.status, self.list = box(V, spacing=8), box(V, spacing=10)
        self.tools = box(H, self.link, button(L("Von GitHub holen", "Fetch from GitHub"), self.from_github), spacing=8)
        for w in (self.status, self.drop, self.tools, self.list):
            self.append(w)
        self.refresh()

    # ---- Anzeige ----
    def refresh(self):
        its, loose = ai.items(), ai.strays()
        self.offers = {k: v for k, v in self.offers.items() if any(i["id"] == k for i in its)}
        clear(self.list)
        fuse = ai.missing_fuse()
        if fuse and (fuse == "fusermount" or any(ai.missing_fuse(i["path"]) for i in its) or not its):
            self.list.append(self.note(ai.fuse_text(fuse) if any(ai.missing_fuse(i["path"]) for i in its) else L("Viele AppImages brauchen FUSE 2. ", "Many AppImages need FUSE 2. ") + ai.fuse_text(fuse)))
        if loose:
            self.list.append(box(H, label(L("%d AppImage(s) in ~/Applications noch ohne Menüeintrag: ", "%d AppImage(s) in ~/Applications without a menu entry: ") % len(loose)
                                          + ", ".join(os.path.basename(p) for p in loose), "dim", wrap=True, hexpand=True),
                                 button(L("Aufnehmen", "Add"), lambda: self.take(loose)), spacing=10, css="note"))
        if its:
            head = box(H, label(L("%d im Menü", "%d in the menu") % len(its), "name", hexpand=True), spacing=8)
            if any(i["github"] for i in its):
                head.append(button(L("Nach Updates suchen", "Check for updates"), self.check))
            self.list.append(head)
            rows = box(V, css="rows")
            for i in its:
                rows.append(self.row(i))
            self.list.append(rows)
        self.list.append(label(L("AppImages prüft niemand, und sie laufen ohne Abschottung. Nur aus Quellen nehmen, denen du vertraust.",
                                 "Nobody reviews AppImages, and they run without a sandbox. Only take them from sources you trust."), "dim small", wrap=True))
        if self.on_count:
            self.on_count(len(self.offers))

    def row(self, i):
        pic = Gtk.Image(pixel_size=40, valign=CENTER)
        if i["icon"].startswith("/") and os.path.exists(i["icon"]):
            pic.set_from_file(i["icon"])
        else:
            pic.set_from_icon_name("application-x-executable")
        offer = self.offers.get(i["id"])
        where = (ai.human(i["size"]) if i["there"] else L("Datei fehlt", "File missing")) + " · " + (L("Updates von GitHub: ", "updates from GitHub: ") + i["github"] if i["github"] else L("ohne Updates", "no updates"))
        text = box(V, box(H, label(i["name"], "name"), label(i["version"], "dim small") if i["version"] else None, label("→ " + offer["tag"], "tag acc") if offer else None, spacing=8),
                   label(i["desc"], "dim small") if i["desc"] else None, label(where, "subtle small" + ("" if i["there"] else " warn"), tooltip_text=i["path"]), spacing=2, hexpand=True)
        return box(H, pic, text, button("Update", lambda: self.update(i, offer), "primary") if offer else None,
                   button(L("Starten", "Start"), lambda: self.start(i)) if i["there"] else None,
                   button(L("Entfernen", "Remove"), lambda: self.ask_remove(i), "remove"), spacing=12, css="row")

    def note(self, text, *buttons, bad=False):
        t = label(text, wrap=True, hexpand=True, selectable=True)
        t.set_focusable(False)      # sonst ist beim Erscheinen der ganze Text markiert
        return box(H, t, *buttons, spacing=8, css="note danger" if bad else "note")

    def say(self, text, *buttons, bad=False):
        clear(self.status)
        self.status.append(self.note(text, *buttons, bad=bad))

    def hush(self):
        clear(self.status)

    # ---- Arbeit im Hintergrund ----
    def work(self, text, fn, done, choice=None):
        """fn(progress, stop) läuft nebenher; done(Ergebnis) danach. Immer nur eins zur Zeit."""
        if self.job:
            return
        self.job, self.stopped, last = True, False, [0]
        lab = label(text + " …", hexpand=True)
        self.say("")
        clear(self.status)
        spin = Gtk.Spinner(spinning=True, width_request=20, height_request=20)
        self.status.append(box(H, spin, lab, button(L("Abbrechen", "Cancel"), lambda: setattr(self, "stopped", True)), spacing=12, css="note"))
        for w in (self.drop, self.tools, self.list):
            w.set_sensitive(False)

        def progress(n, total):
            if n - last[0] > 2 << 20 or n == total:
                last[0] = n
                GLib.idle_add(lab.set_text, "%s … %s%s" % (text, ai.human(n), " / " + ai.human(total) if total else ""))

        def end(r, e):
            self.job = False
            for w in (self.drop, self.tools, self.list):
                w.set_sensitive(True)
            self.hush()
            if isinstance(e, ai.Choice) and choice:
                choice(e)
            elif e:
                self.say(str(e), button("OK", self.hush), bad=True)
                self.refresh()
            else:
                done(r)
                self.refresh()
            return False

        def run():
            try:
                r, e = fn(progress, lambda: self.stopped), None
            except Exception as ex:  # noqa – wird angezeigt
                r, e = None, ex
            GLib.idle_add(end, r, e)
        self.pool.submit(run)

    # ---- Aufnehmen ----
    def choose(self):
        filt = Gtk.FileFilter(name="AppImage")
        for p in ("*.AppImage", "*.appimage"):
            filt.add_pattern(p)
        store = Gio.ListStore.new(Gtk.FileFilter)
        store.append(filt)

        def got(d, res):
            try:
                self.offer_file(d.open_finish(res).get_path())
            except GLib.Error:      # abgebrochen
                pass
        Gtk.FileDialog(title=L("AppImage wählen", "Choose an AppImage"), filters=store).open(self.get_root(), None, got)

    def on_drop(self, _t, files, _x, _y):
        self.drop.remove_css_class("over")
        paths = [f.get_path() for f in files.get_files() if f.get_path()]
        if paths and not self.job:
            self.offer_file(paths[0]) if len(paths) == 1 else self.take(paths)
        return bool(paths)

    def offer_file(self, path):
        """Vor dem Aufnehmen fragen: Beim Öffnen per Doppelklick soll nichts von selbst passieren."""
        try:
            ai.elf_info(path)
        except ai.Error as e:
            self.say(str(e), button("OK", self.hush), bad=True)
            return
        self.say(L("%s ins Menü aufnehmen?", "Add %s to the menu?") % os.path.basename(path), button(L("Abbrechen", "Cancel"), self.hush),
                 button(L("Aufnehmen", "Add"), lambda: self.take([path]), "primary"))

    def take(self, paths, replace=False):
        def fn(progress, stop):
            out, bad = [], []
            for p in paths:
                if stop():
                    break
                try:
                    out.append(ai.add(p, progress=progress, replace=replace))
                except ai.Exists as e:
                    if len(paths) == 1:
                        return e
                    bad.append(str(e))
                except ai.Error as e:
                    bad.append("%s: %s" % (os.path.basename(p), e))
            return out, bad

        def done(r):
            if isinstance(r, ai.Exists):
                self.say(str(r) + L(" Durch diese Datei ersetzen?", " Replace it with this file?"), button(L("Abbrechen", "Cancel"), self.hush),
                         button(L("Ersetzen", "Replace"), lambda: self.take(paths, True), "primary"))
            elif r[1]:
                self.say("\n".join(r[1]), button("OK", self.hush), bad=True)
            elif r[0]:
                self.added(r[0])
        self.work(L("Nehme auf: ", "Adding: ") + ", ".join(os.path.basename(p) for p in paths), fn, done)

    def added(self, its):
        fuse = next(filter(None, (ai.missing_fuse(i["path"]) for i in its)), "")
        self.say(L("Im Menü: ", "In the menu: ") + ", ".join(i["name"] for i in its) + ("\n" + ai.fuse_text(fuse) if fuse else ""),
                 button(L("Starten", "Start"), lambda: self.start(its[0])) if len(its) == 1 and not fuse else None, button("OK", self.hush))

    def from_github(self, asset=None, rel=None, replace=False):
        text = self.link.get_text().strip()
        if not text:
            self.link.grab_focus()
            return

        def fn(progress, stop):
            try:
                return ai.add_github(text, asset, rel, progress, stop, replace)
            except ai.Exists as e:
                return e

        def done(i):
            if isinstance(i, ai.Exists):
                self.say(str(i) + L(" Durch die Version von GitHub ersetzen?", " Replace it with the version from GitHub?"), button(L("Abbrechen", "Cancel"), self.hush),
                         button(L("Ersetzen", "Replace"), lambda: self.from_github(asset, rel, True), "primary"))
                return
            self.link.set_text("")
            self.added([i])

        def choice(c):
            self.say(L("%s %s hat mehrere passende Dateien:", "%s %s has several fitting files:") % (c.release["github"], c.release["tag"]), button(L("Abbrechen", "Cancel"), self.hush))
            rows = box(V, css="rows")
            for a in c.assets:
                rows.append(box(H, label(a["name"], "name", hexpand=True), label(ai.human(a.get("size") or 0), "dim small"),
                                button(L("Nehmen", "Take"), lambda a=a: self.from_github(a, c.release)), spacing=10, css="row"))
            self.status.append(rows)
        self.work(L("Frage GitHub und lade", "Asking GitHub and downloading"), fn, done, choice)

    # ---- Pflegen ----
    def check(self):
        def fn(_p, stop):
            out, bad = {}, []
            for i in ai.items():
                if i["github"] and not stop():
                    try:
                        o = ai.check(i)
                        if o:
                            out[i["id"]] = o
                    except ai.Error as e:
                        bad.append("%s: %s" % (i["name"], e))
            return out, bad

        def done(r):
            self.offers = r[0]
            if r[1]:
                self.say("\n".join(r[1]), button("OK", self.hush), bad=True)
            elif not r[0]:
                self.say(L("Alle AppImages sind aktuell.", "All AppImages are up to date."), button("OK", self.hush))
        self.work(L("Suche neuere Versionen", "Looking for newer versions"), fn, done)

    def update(self, i, offer):
        def done(n):
            self.offers.pop(i["id"], None)
            self.say(L("%s ist jetzt auf %s. Läuft es gerade, gilt das nach dem Neustart des Programms.", "%s is now at %s. If it is running, restart it.") % (n["name"], offer["tag"]), button("OK", self.hush))
        self.work(L("Lade ", "Downloading ") + i["name"], lambda p, s: ai.update(i, offer, p, s), done)

    def ask_remove(self, i):
        def go():
            self.work(L("Entferne ", "Removing ") + i["name"], lambda _p, _s: ai.remove(i), lambda _r: None)
        self.say(L("%s entfernen? Die Datei %s wird gelöscht. Einstellungen des Programms bleiben.", "Remove %s? The file %s is deleted. The app's settings stay.") % (i["name"], i["path"]),
                 button(L("Abbrechen", "Cancel"), self.hush), button(L("Entfernen", "Remove"), go, "remove"))

    def start(self, i):
        try:
            # Über den Menüeintrag, also genau wie aus dem Starter
            a = Gio.DesktopAppInfo.new_from_filename(i["file"])
            a.launch([], self.get_display().get_app_launch_context())
        except (GLib.Error, TypeError) as e:
            self.say(L("%s startet nicht: ", "%s does not start: ") % i["name"] + str(e), button("OK", self.hush), bad=True)


def window_maker():
    """Window Maker Alya zeichnet selbst eine Titelleiste."""
    return "WindowMaker" in os.environ.get("XDG_CURRENT_DESKTOP", "").split(":")


def main(path=None):
    app = Gtk.Application(application_id="org.alya.AppImage", flags=Gio.ApplicationFlags.NON_UNIQUE)

    def start(a):
        css = Gtk.CssProvider()
        css.load_from_string(CSS)
        w = Gtk.ApplicationWindow(application=a, title=L("AppImages", "AppImages"), default_width=820, default_height=640)
        Gtk.StyleContext.add_provider_for_display(w.get_display(), css, Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)
        if not window_maker():
            w.set_titlebar(Gtk.HeaderBar())
        p = Panel()
        body = box(V, label("AppImages", "h1"), p, spacing=14, margin_top=20, margin_bottom=20, margin_start=24, margin_end=24)
        w.set_child(Gtk.ScrolledWindow(child=body, hscrollbar_policy=Gtk.PolicyType.NEVER))
        w.present()
        if path:
            p.offer_file(path)
    app.connect("activate", start)
    app.run([])
