#!/bin/sh
# Baut und installiert nach $PREFIX (Standard: ~/.local). "./install.sh --uninstall" entfernt alles wieder.
# Als eigene Sitzung im Anmeldebildschirm: am einfachsten mit ./installieren.sh (Pakete, Bauen, sudo oder doas).
set -eu
cd "$(dirname "$0")"
PREFIX=${PREFIX:-$HOME/.local}
T=${CARGO_TARGET_DIR:-target}
BINS="wmaker-alya wmclock wmmoon wmweather wmchibi wmcpuwatch wmram wmgpu wmdisk wmtemp wmtape wmwalk wmamp wmifinfo wmacpi wmarchup wmalsamixer wmsound wmbright wmsystemtray wmwireless wmvolume wmlock wprefs wmshare wmshot alya-wmaker-greetd"
SCRIPTS="wmaker-alya-session alya-wmaker-greetd-session alya-wmaker-greetd-setup alya-wmaker-nvidia-setup"
DESK="$PREFIX/share/applications/wmaker-alya.desktop"
SHOT="$PREFIX/share/applications/wmshot.desktop"
SESS="$PREFIX/share/wayland-sessions/wmaker-alya.desktop"
# Damit Discord, Browser und OBS den Bildschirm uebertragen koennen (braucht xdg-desktop-portal-wlr)
case "$PREFIX" in
/usr | /usr/local) PORTAL=$PREFIX/share/xdg-desktop-portal WLR=/etc/xdg/xdg-desktop-portal-wlr UNITS=$PREFIX/lib/systemd/user ;;
*) c=${XDG_CONFIG_HOME:-$HOME/.config}; PORTAL=$c/xdg-desktop-portal WLR=$c/xdg-desktop-portal-wlr UNITS=$c/systemd/user ;;
esac
if [ "${1:-}" = --uninstall ]; then
    rm -f "$PORTAL/windowmaker-portals.conf" "$WLR/WindowMaker" "$UNITS/wmaker-alya-session.target"
    for b in $BINS $SCRIPTS; do rm -f "$PREFIX/bin/$b"; done
    rm -rf "$PREFIX/share/wmaker-alya"
    rm -f "$DESK" "$SHOT" "$SESS"
    echo "Entfernt. Einstellungen in ~/GNUstep bleiben erhalten."
    exit
fi
if [ "$(id -u)" = 0 ]; then
    for b in $BINS; do [ -f "$T/release/$b" ] || { echo "$T/release/$b fehlt: erst als normaler Benutzer 'cargo build --release'." >&2; exit 1; }; done
else
    cargo build --release --locked
fi
mkdir -p "$PREFIX/bin" "$PREFIX/share/applications"
for b in $BINS; do install -m755 "$T/release/$b" "$PREFIX/bin/$b"; done
for b in $SCRIPTS; do install -m755 "assets/$b" "$PREFIX/bin/$b"; done
mkdir -p "$PORTAL" "$WLR" "$UNITS"
install -m644 assets/portal/windowmaker-portals.conf "$PORTAL/windowmaker-portals.conf"
install -m644 assets/portal/wmaker-alya-session.target "$UNITS/wmaker-alya-session.target"
cat > "$WLR/WindowMaker" <<D
# Gilt nur unter Window Maker Alya: womit gefragt wird, was uebertragen werden soll
[screencast]
max_fps=60
chooser_type=dmenu
chooser_cmd=$PREFIX/bin/wmshare
D
rm -rf "$PREFIX/share/wmaker-alya"
cp -r assets "$PREFIX/share/wmaker-alya"
# Von einem USB-Laufwerk (exFAT, NTFS) kommen Rechte mit, die andere Benutzer aussperren, auch den Anmeldebildschirm.
chmod -R u=rwX,go=rX "$PREFIX/share/wmaker-alya"
cat > "$DESK" <<D
[Desktop Entry]
Type=Application
Name=Window Maker Alya
Comment=Window Maker für Wayland, in einem Fenster
Exec="$PREFIX/bin/wmaker-alya"
Icon=$PREFIX/share/wmaker-alya/Icons/GNUstep.xpm
Categories=System;
D
cat > "$SHOT" <<D
[Desktop Entry]
Type=Application
Name=Screenshot
Name[de]=Bildschirmfoto
Comment=Take and mark pictures of the screen (Window Maker Alya)
Comment[de]=Bildschirm aufnehmen und markieren (Window Maker Alya)
Exec="$PREFIX/bin/wmshot"
Icon=$PREFIX/share/wmaker-alya/Icons/wmshot.png
Categories=Graphics;Utility;
Keywords=Screenshot;Foto;
StartupWMClass=wmshot
D
[ -e /usr/share/xdg-desktop-portal/portals/wlr.portal ] || echo "Fuer Bildschirmuebertragungen (Discord, Browser, OBS) fehlt noch: xdg-desktop-portal-wlr"
echo "Installiert nach $PREFIX. Start: $PREFIX/bin/wmaker-alya"
case "$PREFIX" in
/usr | /usr/local)
    # Nur hier suchen die Anmeldebildschirme.
    mkdir -p "$(dirname "$SESS")"
    cat > "$SESS" <<D
[Desktop Entry]
Type=Application
Name=Window Maker Alya
Comment=Window Maker für Wayland
Exec=$PREFIX/bin/wmaker-alya-session
TryExec=$PREFIX/bin/wmaker-alya
DesktopNames=WindowMaker
D
    echo "Im Anmeldebildschirm steht jetzt \"Window Maker Alya\" zur Wahl."
    echo "Anmeldebildschirm im Window-Maker-Stil (braucht greetd), als root: $PREFIX/bin/alya-wmaker-greetd-setup" ;;
*) echo "Eigene Sitzung von einer Textkonsole: $PREFIX/bin/wmaker-alya-session" ;;
esac
