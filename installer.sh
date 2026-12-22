#!/bin/sh
# Öffnet den Installer als Fenster. Ohne Desktop oder auf Wunsch geht es im Terminal weiter (installieren.sh).
cd "$(dirname "$0")" || exit 1
geht() { python3 -I -c 'import gi; gi.require_version("Gtk", "4.0"); gi.require_version("Adw", "1"); from gi.repository import Adw' 2>/dev/null; }
text() { echo "Weiter im Terminal:"; exec sh ./installieren.sh "$@"; }
[ "$(id -u)" != 0 ] || { echo "Bitte als normaler Benutzer starten. Root-Rechte holt sich der Installer selbst." >&2; exit 1; }
[ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || text "$@"
if ! geht; then
    if command -v pacman >/dev/null; then set -- pacman -S --needed python-gobject gtk4 libadwaita
    elif command -v emerge >/dev/null; then set -- emerge --ask --noreplace dev-python/pygobject gui-libs/libadwaita
    else set --; fi
    r=; for x in sudo doas; do command -v $x >/dev/null && { r=$x; break; }; done
    [ $# -gt 0 ] && [ -n "$r" ] && [ -t 0 ] || text
    echo "Für das Fenster fehlen noch Pakete. Dieser Befehl holt sie:"
    echo "    $r $*"
    printf 'Ausführen? Bei "n" geht es im Terminal weiter. [J/n] '
    read -r a
    case "$a" in [nN]*) text ;; esac
    "$r" "$@" && geht || text
fi
# Gentoo baut GTK ohne Desktop-Profil auch ohne Wayland. Dann geht nur X11 oder eben gar kein Fenster.
if ! python3 -I -W ignore -c 'import sys, gi; gi.require_version("Gtk", "4.0"); from gi.repository import Gtk, Gdk; Gtk.init_check(); sys.exit(not Gdk.Display.get_default())' 2>/dev/null; then
    echo "GTK kann hier kein Fenster öffnen. Auf Gentoo fehlt ihm dafür meist das USE-Flag wayland (gui-libs/gtk wayland)."
    text
fi
exec python3 -I -W ignore ./installer.py
