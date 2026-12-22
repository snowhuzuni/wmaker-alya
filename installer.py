#!/usr/bin/env python3
"""Installer für Window Maker Alya als Fenster, im Stil des Gentoo-Installers. Die Arbeit macht installieren.sh."""
import fcntl
import glob
import os
import pty
import re
import shutil
import signal
import socket
import struct
import subprocess
import sys
import termios
import threading

import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Adw", "1")
from gi.repository import Adw, Gdk, Gio, GLib, Gtk, Pango  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "installieren.sh")
LOG = os.path.join(os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state"), "wmaker-alya-installer.log")
PROMPT = "@@PASSWORT@@"
ETC = "/etc"
WIDTH = 820
NEED_GIB = 4
HOME = os.path.expanduser("~")  # hier wird gebaut, siehe installieren.sh

CSS = """
@define-color accent_bg_color #6e5fa6;
@define-color accent_color #a99be0;
@define-color accent_fg_color #ffffff;
.cala-side { background-color: #24272b; }
.cala-side label { color: #d6d8da; }
.cala-side .logo-title { font-size: 28px; font-weight: 800; color: #ffffff; letter-spacing: 1px; }
.cala-side .logo-sub { font-size: 11px; color: #9aa0a6; }
.cala-side list { background: transparent; }
.cala-side row { padding: 10px 22px; border-radius: 0; background: transparent; margin: 0; }
.cala-side row:hover { background-color: alpha(#ffffff, 0.05); }
.cala-side row:selected { background-color: #54487a; }
.cala-side row:selected label { color: #ffffff; font-weight: bold; }
.cala-side row.done label { color: #ffffff; }
.cala-side .step-dot { min-width: 8px; min-height: 8px; border-radius: 99px; background-color: alpha(#ffffff, 0.25); }
.cala-side row:selected .step-dot { background-color: #ffffff; }
.cala-side row.done .step-dot { background-color: #a99be0; }
.page-title { font-size: 22px; font-weight: 700; }
.page-sub { opacity: 0.7; }
.navbar { padding: 10px 16px; border-top: 1px solid alpha(currentColor, 0.12); }
.mode-card { border-radius: 10px; padding: 12px 14px; border: 1px solid alpha(currentColor, 0.14);
             background-color: alpha(currentColor, 0.03); }
.mode-card.active { border-color: #7a6bb0; background-color: alpha(#7a6bb0, 0.16); }
.req-ok { color: #3fb950; }
.req-warn { color: #d29922; }
.req-bad { color: #f85149; }
.welcome-logo { font-size: 46px; font-weight: 800; }
.welcome-sub { font-size: 15px; opacity: 0.8; }
"""


def os_release():
    d = {}
    try:
        for l in open("/etc/os-release"):
            k, _, v = l.strip().partition("=")
            d[k] = v.strip("\"'")
    except OSError:
        pass
    return d


def rust_version():
    env = dict(os.environ, PATH=os.environ.get("PATH", "") + ":" + os.path.expanduser("~/.cargo/bin"))
    try:
        out = subprocess.run(["cargo", "--version"], capture_output=True, text=True, env=env, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return None
    m = re.match(r"cargo 1\.(\d+)", out.stdout)
    return int(m[1]) if m else 0


def clamp(child, size=WIDTH):
    c = Adw.Clamp(maximum_size=size, tightening_threshold=size)
    c.set_child(child)
    return c


def scrolled(child, size=WIDTH):
    s = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
    s.set_child(clamp(child, size))
    return s


def vbox(spacing, top=8, bottom=24):
    return Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=spacing, margin_top=top, margin_bottom=bottom, margin_start=28, margin_end=28)


def icon(ok):
    name = {True: "object-select-symbolic", None: "dialog-warning-symbolic", False: "dialog-error-symbolic"}[ok]
    i = Gtk.Image.new_from_icon_name(name)
    i.add_css_class({True: "req-ok", None: "req-warn", False: "req-bad"}[ok])
    return i


def button(label, name, cb, *classes):
    b = Gtk.Button()
    b.set_child(Adw.ButtonContent(icon_name=name, label=label))
    b.connect("clicked", lambda *_: cb())
    for c in classes:
        b.add_css_class(c)
    return b


class Installer(Adw.ApplicationWindow):
    def __init__(self, app):
        super().__init__(application=app, title="Window Maker Alya installieren")
        self.set_default_size(1120, 760)
        self.style = Adw.StyleManager.get_default()
        self.style.set_color_scheme(Adw.ColorScheme.FORCE_DARK)
        rel = os_release()
        ids = (rel.get("ID", "") + " " + rel.get("ID_LIKE", "")).split()
        self.name = rel.get("NAME", "Unbekanntes System")
        self.known = bool({"arch", "artix", "gentoo"} & set(ids))
        self.init = "systemd" if os.path.isdir("/run/systemd/system") else "OpenRC" if shutil.which("rc-update") else "?"
        self.tools = [t for t in ("sudo", "doas") if shutil.which(t)]
        self.pid = self.fd = None
        self.running = self.finished = False
        self.password = self.dialog = None
        self.answered = False
        self.mode = "install"

        tv = Adw.ToolbarView()
        hb = Adw.HeaderBar()
        hb.set_title_widget(Adw.WindowTitle(title="Window Maker Alya installieren", subtitle=f"{self.name} · {self.init}"))
        theme = Gtk.ToggleButton(icon_name="weather-clear-night-symbolic", active=True, tooltip_text="Hell/Dunkel umschalten")
        theme.add_css_class("flat")
        theme.connect("toggled", lambda b: self.style.set_color_scheme(Adw.ColorScheme.FORCE_DARK if b.get_active() else Adw.ColorScheme.FORCE_LIGHT))
        hb.pack_end(theme)
        tv.add_top_bar(hb)

        side = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        side.add_css_class("cala-side")
        side.set_size_request(240, -1)
        logo = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, margin_top=26, margin_bottom=24, margin_start=22, margin_end=22)
        for text, css in (("wmaker", "logo-title"), ("Window Maker Alya · Wayland", "logo-sub")):
            l = Gtk.Label(label=text, xalign=0)
            l.add_css_class(css)
            logo.append(l)
        side.append(logo)
        self.sidebar = Gtk.ListBox(vexpand=True)
        self.sidebar.connect("row-selected", self.on_sidebar)
        side.append(self.sidebar)

        right = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True)
        head = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4, margin_top=20, margin_bottom=10, margin_start=28, margin_end=28)
        self.page_title = Gtk.Label(xalign=0)
        self.page_title.add_css_class("page-title")
        self.page_sub = Gtk.Label(xalign=0, wrap=True)
        self.page_sub.add_css_class("page-sub")
        head.append(self.page_title)
        head.append(self.page_sub)
        self.head = clamp(head)
        right.append(self.head)
        self.stack = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE, vexpand=True)
        right.append(self.stack)
        self.nav = Gtk.Box(spacing=8)
        self.nav.add_css_class("navbar")
        self.back = button("Zurück", "go-previous-symbolic", lambda: self.go(-1))
        self.next = Gtk.Button()
        self.next_content = Adw.ButtonContent(icon_name="go-next-symbolic", label="Weiter")
        self.next.set_child(self.next_content)
        self.next.connect("clicked", lambda *_: self.go(1))
        self.nav.append(Gtk.Box(hexpand=True))
        for b in (self.back, self.next, button("Abbrechen", "window-close-symbolic", self.close)):
            self.nav.append(b)
        right.append(self.nav)
        body = Gtk.Box()
        body.append(side)
        body.append(right)
        tv.set_content(body)
        self.toast = Adw.ToastOverlay()
        self.toast.set_child(tv)
        self.set_content(self.toast)

        self.rows, self.pages = {}, []
        self.add_page("welcome", "Willkommen", "", self.build_welcome())
        self.add_page("options", "Einrichtung", "Was soll gemacht werden?", self.build_options())
        self.add_page("summary", "Zusammenfassung", "Bitte prüfen. Erst mit dem Knopf unten rechts wird etwas verändert.", self.build_summary())
        self.add_page("install", "Installieren", "", self.build_install())
        self.sidebar.select_row(self.rows["welcome"])
        self.connect("close-request", self.on_close)
        self.connect("realize", self.fit)
        self.check_net()

    def fit(self, *_):
        m = self.get_display().get_monitors().get_item(0)
        if m and (m.get_geometry().height < 800 or m.get_geometry().width < 1150):
            self.maximize()

    # ---- Navigation ----
    def add_page(self, name, title, sub, widget):
        self.stack.add_named(widget, name)
        row, box, dot = Gtk.ListBoxRow(), Gtk.Box(spacing=12), Gtk.Box(valign=Gtk.Align.CENTER)
        dot.add_css_class("step-dot")
        box.append(dot)
        box.append(Gtk.Label(label=title, xalign=0))
        row.set_child(box)
        row.key, row.title, row.sub = name, title, sub
        self.sidebar.append(row)
        self.rows[name] = row
        self.pages.append(name)

    def current(self):
        return self.stack.get_visible_child_name()

    def on_sidebar(self, _list, row):
        if row is None:
            return
        busy = self.running or self.finished
        if (row.key == "install") != busy and (busy or row.key == "install"):
            self.sidebar.select_row(self.rows["install" if busy else self.current()])
            return
        err = row.key == "summary" and self.problem()
        if err:
            self.say(err)
            self.sidebar.select_row(self.rows[self.current()])
            return
        if row.key == "summary":
            self.fill_summary()
        self.stack.set_visible_child_name(row.key)
        self.head.set_visible(row.key != "welcome")
        self.page_title.set_label(("Entfernen" if self.mode == "remove" else row.title) if row.key == "install" else row.title)
        self.page_sub.set_label(row.sub)
        self.page_sub.set_visible(bool(row.sub))
        idx = self.pages.index(row.key)
        for i, n in enumerate(self.pages):
            (self.rows[n].add_css_class if i < idx else self.rows[n].remove_css_class)("done")
        self.back.set_sensitive(idx > 0)
        self.nav.set_visible(row.key != "install")
        last, rm = row.key == "summary", self.mode == "remove"
        self.next_content.set_label(("Entfernen" if rm else "Installieren") if last else "Weiter")
        self.next_content.set_icon_name("go-next-symbolic" if not last else "user-trash-symbolic" if rm else "go-down-symbolic")
        for c in ("suggested-action", "destructive-action"):
            self.next.remove_css_class(c)
        self.next.add_css_class("destructive-action" if last and rm else "suggested-action")

    def go(self, d):
        if d > 0 and self.current() == "summary":
            return self.start()
        i = self.pages.index(self.current())
        self.sidebar.select_row(self.rows[self.pages[max(0, min(len(self.pages) - 2, i + d))]])

    def say(self, t):
        self.toast.add_toast(Adw.Toast(title=GLib.markup_escape_text(t), timeout=5))

    def ask(self, heading, body, answers, cb, extra=None, default=None):
        """answers: (Name, Beschriftung, Aussehen); die erste gilt auch für Escape."""
        new = hasattr(Adw, "AlertDialog")
        d = Adw.AlertDialog(heading=heading, body=body) if new else Adw.MessageDialog(transient_for=self, modal=True, heading=heading, body=body)
        for key, label, look in answers:
            d.add_response(key, label)
            if look:
                d.set_response_appearance(key, look)
        d.set_close_response(answers[0][0])
        if default:
            d.set_default_response(default)
        if extra:
            d.set_extra_child(extra)
        d.connect("response", lambda _d, r: cb(r))
        d.present(self) if new else d.present()
        self.dialog = d

    # ---- Willkommen ----
    def build_welcome(self):
        box = vbox(18, 30, 30)
        logo = Gtk.Label()
        logo.set_markup("Window Maker <span alpha='60%' weight='300'>Alya</span>")
        logo.add_css_class("welcome-logo")
        sub = Gtk.Label(label="Willkommen beim Installationsprogramm für Window Maker Alya.", wrap=True, justify=Gtk.Justification.CENTER)
        sub.add_css_class("welcome-sub")
        desc = Gtk.Label(label="Window Maker als Wayland-Desktop, mit Dock, Clip und Dockapps. Dein bisheriger Desktop bleibt erhalten, "
                         "bei der Anmeldung wählst du, welcher startet.", wrap=True, justify=Gtk.Justification.CENTER, max_width_chars=70)
        desc.add_css_class("dim-label")
        for w in (logo, sub, desc):
            box.append(w)
        g = Adw.PreferencesGroup(title="Systemvoraussetzungen")
        free = shutil.disk_usage(HOME).free / 1024 ** 3
        writable = os.access(HOME, os.W_OK)
        rust = rust_version()
        old = rust is not None and rust < 89
        for ok, title, text in (
                (True if self.known else False, "System", f"{self.name}, {self.init}" + ("" if self.known else ". Unterstützt werden Arch und Gentoo mit ihren Verwandten.")),
                (bool(self.tools), "Root-Rechte", "mit " + " oder ".join(self.tools) if self.tools else "Weder sudo noch doas ist installiert."),
                (False if not writable else True if free >= NEED_GIB else None, "Platz zum Bauen", f"{free:.0f} GiB frei im Home-Ordner, gebraucht werden etwa {NEED_GIB} GiB" if writable else f"In {HOME} darf nicht geschrieben werden."),
                (None if old else True, "Rust", "wird mit installiert" if rust is None else "eingerichtet werden muss es noch: rustup default stable" if rust == 0 else f"1.{rust}" + (" ist zu alt, gebraucht wird 1.89" if old else ""))):
            r = Adw.ActionRow(title=title, subtitle=GLib.markup_escape_text(text))
            r.add_prefix(icon(ok))
            g.add(r)
        self.net = Adw.ActionRow(title="Internetverbindung", subtitle="wird geprüft …")
        self.net_icon = Gtk.Image.new_from_icon_name("content-loading-symbolic")
        self.net.add_prefix(self.net_icon)
        b = Gtk.Button(icon_name="view-refresh-symbolic", valign=Gtk.Align.CENTER, tooltip_text="Erneut prüfen")
        b.add_css_class("flat")
        b.connect("clicked", lambda *_: self.check_net())
        self.net.add_suffix(b)
        g.add(self.net)
        box.append(g)
        self.blocked = None if self.known and self.tools and writable else "Das lässt sich hier nicht installieren, siehe Systemvoraussetzungen."
        return scrolled(box, 760)

    def check_net(self):
        def done(ok):
            self.net.remove(self.net_icon)
            self.net_icon = icon(True if ok else None)
            self.net.add_prefix(self.net_icon)
            self.net.set_subtitle("vorhanden" if ok else "Keine Verbindung. Pakete und Rust-Bibliotheken lassen sich so nicht laden.")

        def work():
            try:
                socket.create_connection(("static.crates.io", 443), 5).close()
                ok = True
            except OSError:
                ok = False
            GLib.idle_add(done, ok)
        threading.Thread(target=work, daemon=True).start()

    # ---- Einrichtung ----
    def build_options(self):
        box = vbox(22)
        there = os.path.exists("/usr/local/bin/wmaker-alya")
        cards, self.cards = self.choice(self.on_mode, (
                ("install", "Aktualisieren" if there else "Installieren", "Pakete holen, bauen und einrichten. Beim ersten Mal dauert das einige Minuten, auf Gentoo mit vielen fehlenden Paketen auch länger."),
                ("remove", "Entfernen", "Nimmt alles wieder weg und holt den vorherigen Anmeldebildschirm zurück. Pakete und deine Einstellungen in ~/GNUstep bleiben.")))
        self.cards["remove"].set_sensitive(there)
        box.append(cards)
        old, self.alya = self.login_screen()
        self.old = old
        self.greeter = self.alya
        keep = f"{old} behalten" if old and not self.alya else "Vorherigen Anmeldebildschirm zurückholen" if self.alya else "Keinen einrichten"
        why = "Alles bleibt, wie es ist. Window Maker Alya erscheint dort zur Auswahl. Empfohlen, bis die Sitzung bei dir gut läuft." if old and not self.alya else \
            "Er gilt ab dem nächsten Neustart wieder." if self.alya else "Es ist keiner eingeschaltet. Window Maker Alya startest du dann von der Textkonsole."
        self.logins, self.login_cards = self.choice(self.on_greeter, (
            ("keep", keep, why),
            ("alya", "Anmeldebildschirm von Window Maker Alya " + ("behalten" if self.alya else "verwenden"), ("" if self.alya else f"Ersetzt {old or 'die Textanmeldung'} ab dem nächsten Neustart. ")
             + "Andere Desktops lassen sich dort weiter auswählen. Zurück geht es jederzeit hier.")), "alya" if self.alya else "keep")
        self.login_title = Gtk.Label(label="Anmeldebildschirm", xalign=0, margin_bottom=-12)
        self.login_title.add_css_class("heading")
        box.append(self.login_title)
        box.append(self.logins)
        self.group = Adw.PreferencesGroup(title="Einstellungen")
        self.packages = Adw.SwitchRow(title="Fehlende Pakete installieren", active=True, subtitle="Aus lassen nur, wenn du sie selbst eingerichtet hast.")
        self.group.add(self.packages)
        every, start = self.threads()
        self.jobs = Adw.SpinRow.new_with_range(1, every, 1)
        self.jobs.set_title("Threads zum Bauen")
        self.jobs.set_subtitle(f"Von {every}. Weniger Threads heißt weniger Hitze, dafür dauert es länger.")
        self.jobs.set_value(start)
        self.group.add(self.jobs)
        self.group2 = None
        if len(self.tools) > 1:
            self.tool = Adw.ComboRow(title="Root-Rechte mit", model=Gtk.StringList.new(self.tools))
            self.group2 = Adw.PreferencesGroup()
            self.group2.add(self.tool)
        box.append(self.group)
        if self.group2:
            box.append(self.group2)
        return scrolled(box)

    @staticmethod
    def choice(cb, cards, active=None):
        box, made, first = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8), {}, None
        for key, title, text in cards:
            c = Gtk.CheckButton(group=first)
            first = first or c
            c.set_active(key == (active or cards[0][0]))
            t = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, margin_start=8)
            for label, css in ((title, "heading"), (text, "dim-label")):
                l = Gtk.Label(label=label, xalign=0, wrap=True)
                l.add_css_class(css)
                t.append(l)
            c.set_child(t)
            c.add_css_class("mode-card")
            if c.get_active():
                c.add_css_class("active")
            c.connect("toggled", cb, key)
            made[key] = c
            box.append(c)
        return box, made

    def login_screen(self):
        """Name des eingeschalteten Anmeldebildschirms, und ob es der von Alya ist."""
        unit = ETC + "/systemd/system/display-manager.service"
        name = os.path.basename(os.path.realpath(unit)).removesuffix(".service") if os.path.exists(unit) else ""
        if self.init == "OpenRC" and os.path.exists(ETC + "/runlevels/default/display-manager"):
            m = re.search(r'^\s*DISPLAYMANAGER="?([^"\s]+)', self.read(ETC + "/conf.d/display-manager"), re.M)
            name = m[1] if m else ""
        alya = name == "greetd" and "alya-wmaker-greetd" in self.read(ETC + "/greetd/config.toml")
        return {"sddm": "SDDM", "gdm": "GDM", "lightdm": "LightDM", "plasmalogin": "Plasma Login", "ly": "Ly"}.get(name, name), alya

    @staticmethod
    def threads():
        """Wie viele es gibt und der Vorschlag: die letzte Wahl, sonst alle, am Laptop die Hälfte. Wie in installieren.sh."""
        every = len(os.sched_getaffinity(0))
        try:
            n = int(open(os.path.join(os.environ.get("XDG_CACHE_HOME") or HOME + "/.cache", "wmaker-alya/threads")).read())
        except (OSError, ValueError):
            n = (every + 1) // 2 if glob.glob("/sys/class/power_supply/BAT*") else every
        return every, max(1, min(n, every))

    @staticmethod
    def read(f):
        try:
            return open(f).read()
        except OSError:
            return ""

    def on_mode(self, card, key):
        (card.add_css_class if card.get_active() else card.remove_css_class)("active")
        if card.get_active():
            self.mode = key
            for w in (self.group, self.logins, self.login_title):
                w.set_visible(key == "install")

    def on_greeter(self, card, key):
        (card.add_css_class if card.get_active() else card.remove_css_class)("active")
        if card.get_active():
            self.greeter = key == "alya"

    def problem(self):
        return self.blocked

    def args(self):
        a = ["--" + (self.tools[self.tool.get_selected()] if len(self.tools) > 1 else self.tools[0])]
        if self.mode == "remove":
            return a + ["--entfernen"]
        a += ["--ja", "--anmeldung" if self.greeter else "--vorherige-anmeldung" if self.alya else "--ohne-anmeldung", "--threads", str(int(self.jobs.get_value()))]
        return a if self.packages.get_active() else a + ["--ohne-pakete"]

    # ---- Zusammenfassung ----
    def build_summary(self):
        box = vbox(18)
        self.plan = Adw.PreferencesGroup()
        box.append(self.plan)
        self.plan_rows = []
        l = Gtk.Label(label="Diese Befehle werden ausgeführt", xalign=0)
        l.add_css_class("heading")
        box.append(l)
        self.probe = Gtk.TextView(monospace=True, editable=False, cursor_visible=False, wrap_mode=Gtk.WrapMode.WORD_CHAR, top_margin=8, bottom_margin=8, left_margin=10, right_margin=10)
        f = Gtk.Frame()
        f.set_child(self.probe)
        box.append(f)
        return scrolled(box)

    def fill_summary(self):
        for r in self.plan_rows:
            self.plan.remove(r)
        on = self.mode == "install"
        rows = [("System", f"{self.name}, {self.init}"), ("Aufgabe", "Installieren oder aktualisieren" if on else "Entfernen")]
        if on:
            rows += [("Ziel", "/usr/local"), ("Threads zum Bauen", f"{int(self.jobs.get_value())} von {self.threads()[0]}"), ("Anmeldebildschirm", "der von Window Maker Alya" + ("" if self.alya else ", ab dem nächsten Neustart") if self.greeter else "der vorherige kommt zurück" if self.alya else "bleibt, wie er ist")]
        self.plan_rows = [Adw.ActionRow(title=a, subtitle=GLib.markup_escape_text(b)) for a, b in rows]
        for r in self.plan_rows:
            self.plan.add(r)
        self.probe.get_buffer().set_text("wird ermittelt …")
        args = self.args()

        def work():
            try:
                p = subprocess.run(["sh", SCRIPT, *args, "--probe"], capture_output=True, text=True, stdin=subprocess.DEVNULL, timeout=180)
                t = (p.stdout + p.stderr).strip()
            except (OSError, subprocess.TimeoutExpired) as e:
                t = str(e)
            t = re.sub(r"\n==> (Fertig|Wahlweise).*", "", t, flags=re.S)
            t = re.sub(r"^\n?==> Window Maker Alya:.*\n(    Probelauf.*\n)?\n?", "", t)
            GLib.idle_add(lambda: self.args() == args and self.probe.get_buffer().set_text(t) and False)
        threading.Thread(target=work, daemon=True).start()

    # ---- Installieren ----
    def build_install(self):
        box = vbox(10, 4, 16)
        self.step = Gtk.Label(xalign=0, wrap=True)
        self.step.add_css_class("title-3")
        self.status = Gtk.Label(xalign=0, ellipsize=Pango.EllipsizeMode.END)
        self.status.add_css_class("dim-label")
        self.error = Gtk.Label(xalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR, selectable=True, visible=False)
        self.error.add_css_class("error")
        self.total = Gtk.ProgressBar(show_text=True)
        self.part = Gtk.ProgressBar()
        self.view = Gtk.TextView(monospace=True, editable=False, cursor_visible=False, wrap_mode=Gtk.WrapMode.WORD_CHAR, top_margin=6, left_margin=6)
        self.log_sw = Gtk.ScrolledWindow(vexpand=True, min_content_height=110)
        self.log_sw.set_child(self.view)
        f = Gtk.Frame()
        f.set_child(self.log_sw)
        self.after = Adw.PreferencesGroup(title="Was als Nächstes?", margin_end=12)
        # Eigener Bereich zum Scrollen, damit die Knöpfe darunter immer zu sehen sind
        self.after_sw = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True, visible=False)
        self.after_sw.set_child(self.after)
        self.after_rows = []
        bb = Gtk.Box(spacing=8)
        self.stop_btn = button("Abbrechen", "process-stop-symbolic", self.ask_stop)
        self.edit_btn = button("Einstellungen ändern", "go-previous-symbolic", self.to_settings)
        self.again_btn = button("Noch einmal versuchen", "view-refresh-symbolic", self.start, "suggested-action")
        self.done_btn = button("Schließen", "object-select-symbolic", self.close, "suggested-action")
        for w in (self.stop_btn, Gtk.Box(hexpand=True), self.edit_btn, self.again_btn, self.done_btn):
            bb.append(w)
        for w in (self.step, self.status, self.error, self.total, self.part, f, self.after_sw, bb):
            box.append(w)
        return clamp(box)

    def steps(self):
        if self.mode == "remove":
            return [("Vorherigen Anmeldebildschirm", 1), ("Entfernen", 1)]
        s = [("Pakete", 4)] if self.packages.get_active() else []
        s += [("Bauen", 10), ("Installieren nach", 1)]
        if self.init == "OpenRC":
            s.append(("Dienste", 1))
        return s + ([("Anmeldebildschirm", 1)] if self.greeter or self.alya else [])

    def start(self):
        self.running, self.finished = True, False
        self.sidebar.select_row(self.rows["install"])
        self.plan_steps, self.at = self.steps(), -1
        self.hints, self.tail, self.line, self.password, self.answered, self.stopped = [], [], "", None, False, False
        self.in_hints = False
        for w in (self.error, self.after_sw, self.edit_btn, self.again_btn, self.done_btn):
            w.set_visible(False)
        self.stop_btn.set_visible(True)
        self.stop_btn.set_sensitive(True)
        self.view.get_buffer().set_text("")
        self.step.set_label("Wird vorbereitet …")
        self.status.set_label("")
        self.progress(0)
        os.makedirs(os.path.dirname(LOG), exist_ok=True)
        self.log = open(LOG, "w")
        # Ein eigenes Terminal: sudo und doas fragen dort nach dem Passwort und merken es sich wie gewohnt.
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 110, 0, 0))
        env = dict(os.environ, SUDO_PROMPT=PROMPT, TERM="dumb", NO_COLOR="1", CARGO_TERM_COLOR="never", CARGO_TERM_PROGRESS_WHEN="always", CARGO_TERM_PROGRESS_WIDTH="100")

        def child():
            os.setsid()
            fcntl.ioctl(0, termios.TIOCSCTTY, 0)
        p = subprocess.Popen(["sh", SCRIPT, *self.args()], stdin=slave, stdout=slave, stderr=slave, env=env, cwd=HERE, preexec_fn=child)
        os.close(slave)
        self.proc, self.fd, self.raw = p, master, b""
        GLib.unix_fd_add_full(GLib.PRIORITY_DEFAULT, master, GLib.IOCondition.IN | GLib.IOCondition.HUP, self.on_data)

    def on_data(self, fd, _cond, *_):
        try:
            data = os.read(fd, 65536)
        except OSError:
            data = b""
        if not data:
            os.close(fd)
            self.fd = None
            threading.Thread(target=lambda: GLib.idle_add(self.on_exit, self.proc.wait()), daemon=True).start()
            return False
        self.raw += data
        # Ein angefangenes Zeichen wartet auf seinen Rest.
        for cut in range(4):
            try:
                text = self.raw[:len(self.raw) - cut].decode()
                self.raw = self.raw[len(self.raw) - cut:]
                break
            except UnicodeDecodeError:
                continue
        else:
            text, self.raw = self.raw.decode(errors="replace"), b""
        self.feed(re.sub(r"\x1b(\[[0-9;?]*[A-Za-z]|\][^\x07]*\x07|[()][A-Z0-9])", "", text))
        return True

    def feed(self, text):
        full = []
        for part in re.split(r"(\r\n|\n|\r)", text):
            if part in ("\r\n", "\n"):
                full.append(self.line)
                self.handle(self.line)
                self.line = ""
            elif part == "\r":
                self.measure(self.line)
                self.line = ""
            else:
                self.line += part
        self.measure(self.line)
        if full:
            keep = [l for l in full if not re.match(r"\s*Building \[", l) and PROMPT not in l]
            self.log.write("\n".join(keep) + "\n" if keep else "")
            self.log.flush()
            buf = self.view.get_buffer()
            buf.insert(buf.get_end_iter(), "\n".join(keep) + "\n" if keep else "")
            if buf.get_line_count() > 8000:
                it = buf.get_iter_at_line(2000)
                buf.delete(buf.get_start_iter(), it[1] if isinstance(it, tuple) else it)
            adj = self.log_sw.get_vadjustment()
            GLib.idle_add(lambda: adj.set_value(adj.get_upper()) or False)
        if self.line.endswith(PROMPT) or re.search(r"doas \(.*\) password: ?$", self.line):
            self.line = ""
            self.need_password()

    def handle(self, l):
        s = l.strip()
        if l.startswith("==> "):
            title = l[4:]
            for i, (name, _w) in enumerate(self.plan_steps):
                if title.startswith(name) and i > self.at:
                    self.at = i
                    self.progress(0)
                    break
            self.in_hints = title.startswith("Wahlweise")
            if not self.in_hints and title != "Fertig":
                self.step.set_label(title)
            self.status.set_label("")
        elif l.startswith("    $ "):
            # Ein neuer Befehl: Fragt er nach dem Passwort, dann zum ersten Mal.
            self.answered = False
            self.status.set_label(s[2:])
        elif self.in_hints and s and ":" in s:
            self.hints.append(s)
        elif s:
            self.measure(l)
            if re.match(r"(Compiling|Downloading|Downloaded|>>> |\(\s*\d+/\d+\))", s):
                self.status.set_label(s)
            self.tail = (self.tail + [s])[-12:]

    def measure(self, l):
        m = re.search(r"Building \[.*?\] (\d+)/(\d+)", l) or re.match(r"\s*\(\s*(\d+)/(\d+)\)", l) or re.search(r">>> (?:Emerging|Installing).*?\((\d+) of (\d+)\)", l)
        if m and int(m[2]):
            self.progress(int(m[1]) / int(m[2]))
            c = re.match(r"\s*Building \[.*?\] (\d+/\d+)(?:: (.*))?", l)
            if c:
                self.status.set_label(f"{c[1]}  {c[2] or ''}")

    def progress(self, part):
        weights = [w for _n, w in self.plan_steps]
        f = 0 if self.at < 0 else (sum(weights[:self.at]) + weights[self.at] * min(part, 1)) / sum(weights)
        self.part.set_fraction(min(part, 1))
        self.total.set_fraction(f)
        self.total.set_text(f"{int(100 * f)} %")

    def send(self, data):
        if self.fd is not None:
            os.write(self.fd, data)

    def need_password(self):
        if self.password is not None and not self.answered:
            self.answered = True
            return self.send(self.password.encode() + b"\n")
        wrong = self.password is not None
        self.password = None
        e = Gtk.PasswordEntry(show_peek_icon=True, activates_default=True)
        tool = self.args()[0][2:]

        def done(r):
            if r == "ok" and self.running:
                self.password, self.answered = e.get_text(), True
                self.send(self.password.encode() + b"\n")
            elif self.running:
                self.stop()
            e.set_text("")
        self.ask("Das Passwort stimmt nicht" if wrong else "Passwort eingeben", f"{tool} braucht dein Passwort, um Dateien nach /usr/local zu legen"
                 + (" und Pakete zu installieren" if self.mode == "install" and self.packages.get_active() else "") + ". Es wird nur an " + tool + " weitergegeben und nicht gespeichert.",
                 [("no", "Abbrechen", None), ("ok", "Weiter", Adw.ResponseAppearance.SUGGESTED)], done, e, "ok")
        GLib.timeout_add(150, lambda: e.grab_focus() and False)

    def ask_stop(self):
        if self.running:
            self.ask("Wirklich abbrechen?", "Du kannst später neu starten. Was schon gebaut ist, muss nicht noch einmal gebaut werden.",
                     [("no", "Weitermachen", None), ("yes", "Installation abbrechen" if self.mode == "install" else "Entfernen abbrechen", Adw.ResponseAppearance.DESTRUCTIVE)], lambda r: r == "yes" and self.stop())

    def stop(self):
        if not self.running:
            return
        self.stopped = True
        self.stop_btn.set_sensitive(False)
        self.send(b"\x03")
        # sudo schaltet an der Passwortfrage auf eigene Verarbeitung; das Skript selbst hört auf das Signal.
        pid = self.proc.pid
        GLib.timeout_add(1500, lambda: self.running and self.proc.poll() is None and self.kill(pid) and False)

    @staticmethod
    def kill(pid):
        try:
            os.killpg(pid, signal.SIGTERM)
        except OSError:
            pass

    def on_exit(self, rc):
        self.running, self.password = False, None
        if self.dialog:
            # Eine Frage, die sich erledigt hat
            self.dialog.force_close() if hasattr(self.dialog, "force_close") else self.dialog.close()
            self.dialog = None
        if self.line.strip():
            self.handle(self.line)
        self.log.write(f"\nEnde: {rc}\n")
        self.log.close()
        self.stop_btn.set_visible(False)
        self.finished = True
        self.status.set_label(f"Protokoll: {LOG}")
        if rc:
            self.step.set_label("Abgebrochen" if self.stopped else "Das hat nicht geklappt")
            if not self.stopped:
                bad = [l for l in self.tail if re.search(r"FEHLER|error|Fehler", l)] or self.tail[-4:]
                self.error.set_label("\n".join(bad[-6:]))
                self.error.set_visible(bool(bad))
            self.edit_btn.set_visible(True)
            self.again_btn.set_visible(True)
            return
        self.at = len(self.plan_steps) - 1
        self.progress(1)
        for r in self.after_rows:
            self.after.remove(r)
        tool = self.args()[0][2:]
        if self.mode == "remove":
            self.step.set_label("Fertig. Window Maker Alya ist entfernt.")
            rows = []
        else:
            self.step.set_label("Fertig! Window Maker Alya ist installiert.")
            rows = [("Anmelden", self.how_to_log_in()),
                    ("Einstellungen", "Im Hauptmenü (Rechtsklick auf den Hintergrund), dort auch die Dockapps")]
            if not self.greeter:
                rows.append(("Anmeldebildschirm später einschalten", f"{tool} alya-wmaker-greetd-setup --enable"))
            rows += [("Wahlweise: " + a.strip(), b.strip()) for a, _c, b in (h.partition(":") for h in self.hints)]
        self.after_rows = [Adw.ActionRow(title=GLib.markup_escape_text(a), subtitle=GLib.markup_escape_text(b), subtitle_selectable=True) for a, b in rows]
        for r in self.after_rows:
            self.after.add(r)
        self.after_sw.set_visible(bool(rows))
        self.done_btn.set_visible(True)

    def how_to_log_in(self):
        if self.greeter != self.alya:
            return "Neu starten, erst dann gilt der andere Anmeldebildschirm. Dort „Window Maker Alya“ wählen"
        if not self.old:
            return "An einer Textkonsole anmelden und wmaker-alya-session starten"
        return "Abmelden und im Anmeldebildschirm „Window Maker Alya“ wählen"

    def to_settings(self):
        self.finished = False
        self.sidebar.select_row(self.rows["options"])

    def on_close(self, *_):
        if self.running:
            self.say("Die Installation läuft noch. Bitte warten oder unten abbrechen.")
        return self.running


class App(Adw.Application):
    def __init__(self):
        super().__init__(application_id="org.alya.WmakerInstaller", flags=Gio.ApplicationFlags.NON_UNIQUE)

    def do_startup(self):
        Adw.Application.do_startup(self)
        css = Gtk.CssProvider()
        css.load_from_string(CSS) if hasattr(css, "load_from_string") else css.load_from_data(CSS.encode(), -1)
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)

    def do_activate(self):
        Installer(self).present()


if __name__ == "__main__":
    sys.exit(App().run(sys.argv[:1]))
