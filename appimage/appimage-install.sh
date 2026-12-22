#!/bin/sh
# Installiert alya-appimage (Befehl und Fenster).   appimage-install.sh [--remove] [ZIEL-WURZEL]   (Standard: /)
# Benutzt von install.sh (Gentoo), snowhuzuni-linux-setup und Window Maker Alya. Aufgenommene AppImages laufen auch ohne dieses Programm weiter.
set -eu
src=$(cd "$(dirname "$0")" && pwd)
rm_only=; [ "${1:-}" = --remove ] && { rm_only=1; shift; }
R=${1:-}; R=${R%/}
lib=$R/usr/local/lib/alya-appimage
rm -rf "$lib"
rm -f "$R/usr/local/bin/alya-appimage" "$R/usr/share/applications/org.alya.AppImage.desktop"
[ -z "$rm_only" ] || exit 0
umask 022
mkdir -p "$lib" "$R/usr/local/bin" "$R/usr/share/applications"
install -m 644 "$src/alya_appimage.py" "$src/alya_appimage_ui.py" "$lib/"
install -m 755 "$src/alya-appimage" "$lib/"
ln -sfn ../lib/alya-appimage/alya-appimage "$R/usr/local/bin/alya-appimage"
install -m 644 "$src/org.alya.AppImage.desktop" "$R/usr/share/applications/"
