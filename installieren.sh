#!/bin/sh
# Richtet Window Maker Alya auf Arch (auch CachyOS, Artix …) und Gentoo ein: Pakete, Bauen, Installieren,
# auf Wunsch der Anmeldebildschirm. Läuft in bash, zsh, dash und über installieren.fish auch aus fish.
set -eu
cd "$(dirname "$0")"

hilfe() {
    cat <<H
./installieren.sh [OPTIONEN]
    --anmeldung          auch den Anmeldebildschirm (greetd) einrichten und einschalten
    --ohne-anmeldung     nicht danach fragen, der bisherige bleibt
    --vorherige-anmeldung  den früheren Anmeldebildschirm zurückholen, falls der von Alya eingeschaltet ist
    --ohne-schluesselbund  gnome-keyring und KWallet nicht beim Anmelden entsperren lassen
    -j, --threads ZAHL   so viele Threads darf das Bauen höchstens nutzen, gegen Hitze am Laptop (sonst wird
                         gefragt; die Wahl wird gemerkt, Laptops schlagen die Hälfte vor)
    --ohne-pakete        keine Pakete installieren (alles ist schon da)
    --sudo | --doas      womit root-Rechte geholt werden (sonst: was da ist, sudo zuerst)
    --prefix ORDNER      Ziel, Standard /usr/local
    -y, --ja             nicht nachfragen (der Anmeldebildschirm bleibt dabei aus)
    -n, --probe          nur zeigen, was getan würde
    --entfernen          alles wieder entfernen (Einstellungen in ~/GNUstep bleiben)
H
}
ja=0 probe=0 threads= bund=1 anmeldung=frage pakete=1 weg=0 root=${ALYA_ROOT:-} PREFIX=${PREFIX:-/usr/local}
while [ $# -gt 0 ]; do
    case "$1" in
    --anmeldung) anmeldung=ja ;;
    --ohne-anmeldung) anmeldung=nein ;;
    --vorherige-anmeldung) anmeldung=vorher ;;
    --ohne-schluesselbund) bund=0 ;;
    --ohne-pakete) pakete=0 ;;
    -j | --threads) [ $# -gt 1 ] || { hilfe; exit 1; }; threads=${2:-leer}; shift ;;
    --threads=*) threads=${1#*=}; threads=${threads:-leer} ;;
    -j[0-9]*) threads=${1#-j} ;;
    --sudo) root=sudo ;;
    --doas) root=doas ;;
    --prefix) [ $# -gt 1 ] || { hilfe; exit 1; }; PREFIX=$2; shift ;;
    -y | --ja) ja=1 ;;
    -n | --probe) probe=1 ;;
    --entfernen) weg=1 ;;
    -h | --help | --hilfe) hilfe; exit ;;
    *) hilfe; exit 1 ;;
    esac
    shift
done

# Gebaut wird immer im Home. Auf USB-Laufwerken mit exFAT oder NTFS scheitert cargo mit "Text file busy" oder "Permission denied".
bau=${XDG_CACHE_HOME:-$HOME/.cache}/wmaker-alya
CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$bau/target}
export CARGO_TARGET_DIR

schritt() { printf '\n==> %s\n' "$*"; }
info() { printf '    %s\n' "$*"; }
ende() { printf 'FEHLER: %s\n' "$*" >&2; exit 1; }
zeig() { printf '    $ %s\n' "$*"; }
tu() { zeig "$@"; [ $probe = 1 ] || "$@"; }
als_root() { zeig "$root" "$@"; [ $probe = 1 ] || "$root" "$@"; }
frage() { # Standard: nein
    [ $ja = 0 ] && [ -t 0 ] || return 1
    printf '    %s [j/N] ' "$1"
    read -r a || return 1
    case "$a" in [jJyY]*) return 0 ;; *) return 1 ;; esac
}

[ "$(id -u)" != 0 ] || ende "Bitte als normaler Benutzer starten. Root-Rechte holt sich das Skript selbst mit sudo oder doas."
case "$root" in
"") for r in sudo doas; do command -v $r >/dev/null && { root=$r; break; }; done; [ -n "$root" ] || ende "Weder sudo noch doas gefunden." ;;
sudo | doas) command -v "$root" >/dev/null || ende "$root ist nicht installiert." ;;
*) ende "ALYA_ROOT muss sudo oder doas sein." ;;
esac

ID='' ID_LIKE='' NAME=''
[ ! -r /etc/os-release ] || . /etc/os-release
case " $ID $ID_LIKE " in
*" gentoo "*) system=gentoo ;;
*" arch "* | *" artix "*) system=arch ;;
*) system=anderes ;;
esac
if [ -d /run/systemd/system ]; then init=systemd
elif command -v rc-update >/dev/null; then init=openrc
else init=anderes; fi
schritt "Window Maker Alya: ${NAME:-unbekanntes System}, $init, $root"
[ $probe = 0 ] || info "Probelauf, es wird nichts verändert."

if [ $weg = 1 ]; then
    if [ -f /etc/greetd/config.toml ] && grep -q alya-wmaker-greetd /etc/greetd/config.toml && [ -x "$PREFIX/bin/alya-wmaker-greetd-setup" ]; then
        schritt "Vorherigen Anmeldebildschirm zurückholen"
        als_root "$PREFIX/bin/alya-wmaker-greetd-setup" --undo
    fi
    if grep -qs '^# alya-wmaker-greetd: Schl' /etc/pam.d/* && [ -x "$PREFIX/bin/alya-wmaker-greetd-setup" ]; then
        als_root "$PREFIX/bin/alya-wmaker-greetd-setup" --keyring-weg
    fi
    if [ -e /etc/nvidia/nvidia-application-profiles-rc.d/50-wmaker-alya ] && [ -x "$PREFIX/bin/alya-wmaker-nvidia-setup" ]; then
        als_root "$PREFIX/bin/alya-wmaker-nvidia-setup" --undo
    fi
    schritt "Entfernen"
    als_root env PREFIX="$PREFIX" sh ./install.sh --uninstall
    [ ! -e /usr/local/lib/alya-appimage ] || [ -e /usr/local/lib/gentoo-alya/alya_appimage.py ] || als_root sh ./appimage/appimage-install.sh --remove /
    # Nur Abbilder des Aussehens und der zuletzt gewählte Benutzer, keine Einstellungen.
    [ ! -d /var/lib/alya-wmaker-greetd ] || als_root rm -rf /var/lib/alya-wmaker-greetd
    [ ! -d "$bau" ] || tu rm -rf "$bau"
    exit
fi

# ---- Threads ----------------------------------------------------------------------------------------

# Dieselbe Regel für den Vorschlag steht in installer.py.
alle=$(nproc 2>/dev/null || getconf _NPROCESSORS_ONLN 2>/dev/null || echo 1)
zahl() { case "$1" in "" | *[!0-9]* | 0*) return 1 ;; esac; [ ${#1} -le 4 ]; }
akku() { for s in /sys/class/power_supply/BAT*; do [ ! -e "$s" ] || return 0; done; return 1; }
if [ -n "$threads" ]; then
    zahl "$threads" || ende "--threads braucht eine Zahl ab 1, zum Beispiel --threads 2."
else
    vorschlag=$(cat "$bau/threads" 2>/dev/null || true)
    if ! zahl "$vorschlag"; then
        vorschlag=$alle
        if akku; then vorschlag=$(((alle + 1) / 2)); fi
    fi
    [ "$vorschlag" -le "$alle" ] || vorschlag=$alle
    threads=$vorschlag
    if [ $ja = 0 ] && [ $probe = 0 ] && [ -t 0 ]; then
        schritt "Threads"
        info "Weniger Threads heißt weniger Hitze, dafür dauert das Bauen länger."
        while :; do
            printf '    Wie viele von %s Threads darf das Bauen nutzen? [%s] ' "$alle" "$vorschlag"
            read -r a || a=
            a=${a:-$vorschlag}
            if zahl "$a"; then threads=$a; break; fi
            info "Bitte eine Zahl von 1 bis $alle."
        done
    fi
fi
[ "$threads" -le "$alle" ] || threads=$alle
info "Bauen mit $threads von $alle Threads (ändern: --threads ZAHL)"
if [ $probe = 0 ]; then mkdir -p "$bau"; echo "$threads" >"$bau/threads"; fi

# ---- Pakete ---------------------------------------------------------------------------------------

# Fragt nach dem Passwort, wenn ein Programm root-Rechte braucht. Die Namen stehen auch in crates/wmaker/src/dock.rs.
agent_da() {
    for f in /usr/libexec/polkit-*-agent-1 /usr/lib/polkit-*-agent-1 /usr/lib/polkit-gnome/polkit-*-agent-1 /usr/lib/mate-polkit/polkit-*-agent-1 /usr/bin/lxqt-policykit-agent /usr/bin/lxpolkit; do
        [ ! -x "$f" ] || return 0
    done
    return 1
}
arch_pakete() {
    set -- base-devel git pkgconf pango cairo glib2 libxkbcommon libinput seatd mesa pam alsa-lib wayland hwdata \
        xorg-xwayland xkeyboard-config dbus polkit noto-fonts gsettings-desktop-schemas \
        xdg-desktop-portal xdg-desktop-portal-gtk xdg-desktop-portal-wlr pipewire pipewire-pulse wireplumber
    set -- "$@" udisks2
    # AppImages: die meisten brauchen libfuse.so.2 zum Starten, der Rest ist für alya-appimage
    set -- "$@" fuse2 squashfs-tools python python-gobject gtk4
    # mpv meldet sich erst damit bei wmamp, wmtape, wmwalk und den Medientasten.
    [ ! -x /usr/bin/mpv ] || set -- "$@" mpv-mpris
    agent_da || set -- "$@" polkit-gnome
    # Ohne das fragt KWallet von KDE nach jeder Anmeldung nach dem Passwort.
    [ ! -x /usr/bin/startplasma-wayland ] || set -- "$@" kwallet-pam
    # rustup bringt cargo auch mit und verträgt sich nicht mit dem Paket rust.
    command -v cargo >/dev/null || set -- "$@" rust
    [ "$anmeldung" = nein ] || [ "$anmeldung" = vorher ] || set -- "$@" greetd
    if [ $init = openrc ]; then
        set -- "$@" elogind
        [ "$anmeldung" = nein ] || [ "$anmeldung" = vorher ] || set -- "$@" greetd-openrc
    fi
    # Nennt nur, was fehlt, und kennt Ersatzpakete wie mesa-git.
    fehlt=$(pacman -T "$@" || true)
    [ -n "$fehlt" ] || { info "Alles schon da."; return; }
    set -- --needed
    [ $ja = 0 ] || set -- "$@" --noconfirm
    # shellcheck disable=SC2086
    als_root pacman -S "$@" $fehlt || ende "pacman ist gescheitert. Bei \"404\" oder fehlenden Paketen erst das System aktualisieren: $root pacman -Syu"
}

# Portage erlaubt Datei oder Ordner.
portage_datei() { if [ -f "/etc/portage/$1" ]; then echo "/etc/portage/$1"; else echo "/etc/portage/$1/wmaker-alya"; fi; }
portage_zeilen() { # DATEI ZEILE...
    d=$(portage_datei "$1"); shift
    neu=
    for z in "$@"; do grep -qsxF "$z" "$d" || neu="$neu$z
"; done
    [ -n "$neu" ] || return 0
    info "$d:"; printf '%s' "$neu" | sed 's/^/      /'
    [ $probe = 0 ] || return 0
    "$root" mkdir -p "$(dirname "$d")"
    printf '%s' "$neu" | "$root" tee -a "$d" >/dev/null
}
gentoo_pakete() {
    set -- dev-vcs/git virtual/pkgconfig x11-libs/pango x11-libs/cairo dev-libs/glib x11-libs/libxkbcommon dev-libs/libinput \
        sys-auth/seatd media-libs/mesa sys-libs/pam media-libs/alsa-lib dev-libs/wayland sys-apps/hwdata x11-base/xwayland \
        x11-misc/xkeyboard-config sys-apps/dbus sys-auth/polkit media-fonts/noto gnome-base/gsettings-desktop-schemas \
        sys-apps/xdg-desktop-portal sys-apps/xdg-desktop-portal-gtk gui-libs/xdg-desktop-portal-wlr media-video/pipewire media-video/wireplumber
    command -v cargo >/dev/null || set -- "$@" dev-lang/rust-bin
    set -- "$@" sys-fs/udisks
    # AppImages: die meisten brauchen libfuse.so.2 (Slot 0) zum Starten, der Rest ist für alya-appimage
    set -- "$@" sys-fs/fuse:0 sys-fs/squashfs-tools dev-python/pygobject gui-libs/gtk
    agent_da || set -- "$@" gnome-extra/polkit-gnome
    [ ! -x /usr/bin/startplasma-wayland ] || set -- "$@" kde-plasma/kwallet-pam
    [ "$anmeldung" = nein ] || [ "$anmeldung" = vorher ] || set -- "$@" gui-libs/greetd
    if [ $init = openrc ]; then
        set -- "$@" sys-auth/elogind
        [ "$anmeldung" = nein ] || [ "$anmeldung" = vorher ] || set -- "$@" gui-libs/display-manager-init
    fi
    fehlt=
    for p in "$@"; do portageq has_version / "$p" || fehlt="$fehlt $p"; done
    # Ohne diese USE-Flags fehlt der Zugriff auf die Grafikkarte bzw. der Ton.
    if [ $init = openrc ]; then s="sys-auth/seatd elogind"; else s="sys-auth/seatd systemd"; fi
    u=${s#* }
    portageq has_version / "sys-auth/seatd[$u]" || fehlt="$fehlt sys-auth/seatd"
    portageq has_version / "media-video/pipewire[sound-server]" || fehlt="$fehlt media-video/pipewire"
    # Nur in den Desktop-Profilen an. Ohne es zeichnen Wayland-Programme ohne Grafikkarte oder starten nicht.
    portageq has_version / "media-libs/mesa[wayland]" || fehlt="$fehlt media-libs/mesa"
    n=
    if portageq has_version / x11-drivers/nvidia-drivers; then
        n="x11-drivers/nvidia-drivers wayland"
        portageq has_version / "x11-drivers/nvidia-drivers[wayland]" || fehlt="$fehlt x11-drivers/nvidia-drivers"
    fi
    [ -n "$fehlt" ] || { info "Alles schon da."; return; }
    portage_zeilen package.use "$s" "media-video/pipewire sound-server" "media-libs/mesa wayland" ${n:+"$n"}
    set -- --changed-use --verbose
    if [ $ja = 0 ]; then set -- "$@" --ask; else set -- "$@" --ask=n; fi
    # Auch Portage soll sich daran halten. Wer in make.conf schon weniger eingestellt hat, behält das.
    if [ "$threads" -lt "$alle" ]; then
        m=$(portageq envvar MAKEOPTS 2>/dev/null | sed -n 's/.*\(-j\|--jobs=\) *\([0-9][0-9]*\).*/\2/p')
        if ! zahl "$m" || [ "$m" -gt "$threads" ]; then m=$threads; fi
        set -- env MAKEOPTS="-j$m -l$m" emerge --jobs=1 "$@"
    else
        set -- emerge "$@"
    fi
    # shellcheck disable=SC2086
    als_root "$@" $(printf '%s\n' $fehlt | sort -u) || ende "emerge ist gescheitert, siehe oben. Nennt es fehlende USE-Flags oder Keywords, diese in /etc/portage eintragen und noch einmal starten."
}

if [ $pakete = 1 ]; then
    schritt "Pakete"
    case $system in
    arch) arch_pakete ;;
    gentoo) gentoo_pakete ;;
    *) ende "Dieses System kenne ich nicht. Pakete selbst installieren (Liste im Skript), dann: $0 --ohne-pakete" ;;
    esac
fi

# ---- Bauen und installieren -----------------------------------------------------------------------

schritt "Bauen (beim ersten Mal einige Minuten)"
PATH="$PATH:$HOME/.cargo/bin"
if [ $probe = 0 ]; then
    command -v cargo >/dev/null || ende "cargo fehlt (Arch: rust, Gentoo: dev-lang/rust-bin)"
    # rustup ohne eingerichtete Version
    cargo --version >/dev/null 2>&1 || ende "cargo geht noch nicht. Bei rustup zuerst: rustup default stable"
    v=$(cargo --version | sed 's/^cargo 1\.\([0-9]*\).*/\1/')
    case "$v" in *[!0-9]* | "") ;; *) [ "$v" -ge 89 ] || ende "Rust 1.$v ist zu alt, gebraucht wird mindestens 1.89." ;; esac
fi
info "Gebaut wird in $CARGO_TARGET_DIR"
tu cargo build --release --locked -j "$threads"
schritt "Installieren nach $PREFIX"
als_root env PREFIX="$PREFIX" CARGO_TARGET_DIR="$CARGO_TARGET_DIR" sh ./install.sh
# Nimmt AppImages ins Menü auf, damit der Starter sie findet. Auf Gentoo mit dem Alya Package Tool ist es schon da.
[ -e /usr/local/lib/gentoo-alya/alya_appimage.py ] || als_root sh ./appimage/appimage-install.sh /

if [ $init = openrc ]; then
    schritt "Dienste (OpenRC)"
    for d in "elogind boot" "dbus default"; do
        n=${d% *}; l=${d#* }
        if [ ! -e "/etc/init.d/$n" ]; then info "$n ist nicht installiert."
        elif [ -e "/etc/runlevels/boot/$n" ] || [ -e "/etc/runlevels/default/$n" ]; then info "$n startet schon von selbst."
        else als_root rc-update add "$n" "$l"; fi
    done
fi

# ---- Anmeldebildschirm ----------------------------------------------------------------------------

if [ "$anmeldung" = frage ]; then
    schritt "Anmeldebildschirm"
    info "alya-wmaker-greetd ersetzt den bisherigen Login-Manager ab dem nächsten Neustart."
    info "Zurück geht es jederzeit mit: $root $PREFIX/bin/alya-wmaker-greetd-setup --undo"
    if frage "Den bisherigen ersetzen? Bei \"n\" bleibt er."; then anmeldung=ja; fi
fi
if [ "$anmeldung" = ja ]; then
    schritt "Anmeldebildschirm einrichten"
    als_root "$PREFIX/bin/alya-wmaker-greetd-setup" --enable "$(id -un)"
fi

if [ "$anmeldung" = vorher ] && grep -qs alya-wmaker-greetd /etc/greetd/config.toml; then
    schritt "Anmeldebildschirm: den vorherigen zurückholen"
    als_root "$PREFIX/bin/alya-wmaker-greetd-setup" --undo
fi

# ---- NVIDIA ---------------------------------------------------------------------------------------

case "$(sh ./assets/alya-wmaker-nvidia-setup --pruefen 2>/dev/null)" in
nvidia)
    schritt "NVIDIA-Treiber einstellen"
    info "Zurück: $root $PREFIX/bin/alya-wmaker-nvidia-setup --undo"
    als_root "$PREFIX/bin/alya-wmaker-nvidia-setup" || info "Ging nicht. Window Maker ist trotzdem installiert."
    ;;
nouveau)
    schritt "NVIDIA-Karte mit dem freien Treiber nouveau"
    info "Das geht, ist in Spielen aber langsamer als der Treiber von NVIDIA."
    ;;
fehlt)
    schritt "NVIDIA-Karte ohne Treiber"
    case $system in
    gentoo) info "VIDEO_CARDS=\"nvidia\" in make.conf, dann: $root emerge --ask x11-drivers/nvidia-drivers" ;;
    *) info "Arch: $root pacman -S nvidia-open (anderer Kernel: nvidia-open-dkms), CachyOS: $root chwd -a. Karten vor der GTX 16 brauchen einen älteren Treiber." ;;
    esac
    info "Danach neu starten und dieses Skript noch einmal aufrufen."
    ;;
esac

# Auch wenn der bisherige Anmeldebildschirm bleibt: Sonst fragt gnome-keyring oder KWallet nach jeder Anmeldung noch einmal nach dem Passwort.
if [ $bund = 1 ] && [ "$anmeldung" != ja ] && p=$(sh ./assets/alya-wmaker-greetd-setup --keyring-pruefen 2>/dev/null); then
    schritt "Schlüsselbund beim Anmelden entsperren"
    info "Eintrag in $p. Ändert passwd das Passwort, zieht der Schlüsselbund mit. Zurück: $root $PREFIX/bin/alya-wmaker-greetd-setup --keyring-weg"
    als_root "$PREFIX/bin/alya-wmaker-greetd-setup" --keyring || info "Ging nicht. Window Maker läuft trotzdem, nur die Abfrage bleibt."
fi

# Nur nennen, nicht einrichten: Zwei Netzwerkdienste nebeneinander stören sich.
da() { for d in /usr/lib /usr/libexec /usr/lib/bluetooth /usr/libexec/bluetooth /usr/bin /usr/sbin; do [ ! -x "$d/$1" ] || return 0; done; return 1; }
holen() { # ARCH-PAKET GENTOO-PAKET DIENST: der fertige Befehl für dieses System
    if [ $system = gentoo ]; then p="emerge --ask $2"; else p="pacman -S $1"; [ $init != openrc ] || p="$p $1-openrc"; fi
    if [ $init = openrc ]; then echo "$root $p && $root rc-update add $3 default && $root rc-service $3 start"
    else echo "$root $p && $root systemctl enable --now $3"; fi
}
fehlt=
da NetworkManager || fehlt="$fehlt|WLAN in wmwireless braucht NetworkManager (nur, wenn nichts anderes das Netz verwaltet): $(holen networkmanager net-misc/networkmanager NetworkManager)"
da bluetoothd || fehlt="$fehlt|Bluetooth in wmwireless braucht bluez: $(holen bluez net-wireless/bluez bluetooth)"
da power-profiles-daemon || da tuned-ppd || fehlt="$fehlt|Energieprofile in wmacpi brauchen power-profiles-daemon: $(holen power-profiles-daemon sys-power/power-profiles-daemon power-profiles-daemon)"
if [ -n "$fehlt" ]; then
    schritt "Wahlweise: diese Dockapps brauchen noch einen Dienst"
    printf '%s\n' "${fehlt#|}" | tr '|' '\n' | while read -r z; do info "$z"; done
    info "Ohne sie läuft alles andere."
fi

schritt "Fertig"
info "Im Anmeldebildschirm \"Window Maker Alya\" wählen oder von einer Textkonsole: $PREFIX/bin/wmaker-alya-session"
[ "$anmeldung" = ja ] || info "Anmeldebildschirm später: $root $PREFIX/bin/alya-wmaker-greetd-setup --enable"
info "Entfernen: $0 --entfernen"
