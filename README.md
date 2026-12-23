# Window Maker Alya

**Window Maker 0.96.0 as a Wayland compositor, rewritten in Rust with [Smithay](https://github.com/Smithay/smithay).**

Dock, Clip, drawers, menus, WPrefs and the NeXT look are here, with XWayland, several monitors, HiDPI, a lock screen and more than 15 dockapps. It runs as its own session or as a window inside your desktop. There is an installer for Arch and Gentoo (systemd or OpenRC). NVIDIA support is built in but untested. The interface is in German and English, the rest of this page is in German.

    git clone https://github.com/snowhuzuni/wmaker-alya && cd wmaker-alya
    cargo run --release --bin wmaker-alya        # try it in a window, installs nothing
    ./installer.sh                               # install it

This is an independent project, not an official release of [Window Maker](https://www.windowmaker.org/).

---

Window Maker 0.96.0 als Wayland-Compositor, neu geschrieben in Rust (mit Smithay). Dazu acht
Dockapp-Pakete: sieben als eigenständige Wayland-Programme, `libdockapp` als Rust-Bibliothek. Neu sind `wmwireless` (WLAN, Bluetooth), `wmsound` (Ton), `wmbright` (Helligkeit), `wmram` (Arbeitsspeicher), `wmgpu` (Grafikkarte), `wmdisk` (Festplatte), `wmtemp` (Temperatur), `wmtape`, `wmwalk` und `wmamp` (Musik), `wmmoon` (Mondphase), `wmchibi` (Pixel-Begleiterin).

## Installation

Arch (auch CachyOS, Artix) und Gentoo, mit systemd oder OpenRC, mit sudo oder doas:

    ./installer.sh                               # als Fenster
    ./installieren.sh                            # im Terminal, aus fish auch ./installieren.fish
    ./installieren.sh --probe                    # zeigt nur, was getan würde
    ./installieren.sh --threads 4                # baut mit höchstens 4 Threads, gegen Hitze am Laptop
    ./installieren.sh --entfernen                # alles wieder weg, Einstellungen bleiben

Der Anmeldebildschirm bleibt der bisherige oder wird durch den von Window Maker Alya ersetzt, das lässt sich wählen und später ändern.
Das Fenster braucht GTK 4 und libadwaita; fehlen sie, bietet `installer.sh` an, sie zu holen, oder macht im Terminal weiter.

Gebaut wird in `~/.cache/wmaker-alya`, der Ordner selbst darf also auch auf einem USB-Laufwerk liegen.
Als normaler Benutzer starten. Das Skript installiert die Pakete, baut (Rust ab 1.89) und installiert nach `/usr/local`.
Danach fragt es, ob auch der Anmeldebildschirm eingerichtet werden soll. Alle Optionen: `--help`.
Auf anderen Systemen die Pakete selbst installieren (Liste im Skript), dann `./installieren.sh --ohne-pakete`.

Auf Gentoo trägt es `sys-auth/seatd elogind` (bzw. `systemd`), `media-video/pipewire sound-server` und `media-libs/mesa wayland` in `package.use` ein,
auf OpenRC außerdem `elogind` und `dbus` in die Runlevel. PipeWire startet dort die Sitzung selbst.
Pakete und USE-Einträge bleiben beim Entfernen stehen.
NetworkManager, BlueZ und power-profiles-daemon (für `wmwireless` und `wmacpi`) richtet das Skript nicht ein, es nennt am Ende nur, was fehlt.

## Ausprobieren ohne Installation

    cargo run --release --bin wmaker-alya        # läuft als Fenster im vorhandenen Desktop
    ./install.sh                                 # nur nach ~/.local, --uninstall entfernt es wieder

Optionen: `--size 1600x900`, `--exec BEFEHL`. Tastaturlayout: `XKB_DEFAULT_LAYOUT`, sonst das von KDE.

## Bedienung

| Aktion | |
|---|---|
| Rechtsklick auf den Hintergrund, Umschalt+Alt+F12 | Hauptmenü |
| Mittelklick auf den Hintergrund, Umschalt+Alt+F11 | Fensterliste |
| Titelleiste ziehen / Doppelklick / Rechtsklick | verschieben / einrollen / Fenstermenü |
| Strg- bzw. Umschalt-Doppelklick | senkrecht bzw. waagerecht maximieren |
| Alt + links / rechts ziehen | Fenster verschieben / Größe ändern |
| Super+Leertaste | Anwendungsstarter: Namen tippen, Eingabetaste |
| Alt+Tab, Alt+Umschalt+Tab, Alt+1…4 | Fenster vor, Fenster zurück, Arbeitsfläche wechseln |
| Symbol ins Dock ziehen / herausziehen | andocken / entfernen |
| Symbol oder Dockapp im Dock ziehen | umsortieren: die anderen rücken schon beim Ziehen zur Seite |
| Rechtsklick auf das oberste Dock-Symbol → „Dock sperren“ | Dock, Dockapps und Schubladen lassen sich nicht mehr versehentlich verschieben; nochmal wählen entsperrt |
| Rechtsklick auf den Clip → „Clip sperren“ | dasselbe für den Clip und seine Symbole, unabhängig vom Dock |
| Rechtsklick auf den Clip → „Platz für den Clip freihalten“ | neue und maximierte Fenster lassen den Clip und seine Symbole frei wie das Dock (ab Werk aus). Nur wenn der Clip an einem Rand liegt; bei „von selbst aufklappen“ zählt nur der Clip selbst |
| Rechtsklick auf den Clip → „Leiste vor den Fenstern“ | Clip, seine Symbole, laufende Programme und minimierte Fenster liegen gemeinsam über den Fenstern (ab Werk an) oder gemeinsam dahinter. Minimierte Fenster hängen am Clip und wandern mit, wenn er verschoben wird. Das Dock bleibt vorn, Vollbild verdeckt alles |
| Oberstes Dock-Symbol ziehen | ganzes Dock verschieben: hoch, runter, linke oder rechte Seite |
| Doppelklick im Dock | starten |
| Symbol neben den Clip ziehen / wegziehen | dort befestigen / entfernen |
| Clip in der Mitte ziehen | verschieben, samt seiner Symbole (die Ecken wechseln die Arbeitsfläche) |
| Doppelklick auf den Clip | seine Symbole ein- und ausklappen |
| Druck, Super+Umschalt+S | Bildschirmfoto: Bereich ziehen, Fenster anklicken oder Eingabetaste für den ganzen Bildschirm |
| Super+Druck | Lucyna Shot (Spectacle ohne Plasma): Bereich fotografieren, markieren, speichern |
| Super+Umschalt+R | Lucyna Shot: Bereich filmen; noch einmal beendet die Aufnahme |
| Umschalt+Druck / Alt+Druck | sofort alles / das aktive Fenster |
| Super+Q | aktives Fenster schließen |
| Super+E | Dateimanager öffnen: der in WPrefs → Sonstiges gewählte, sonst der des Systems |
| Super+F | Vollbild an und aus für das aktive Fenster |
| Super+V | Verlauf der Zwischenablage |
| Tasten für Lautstärke und Helligkeit | ändern in 5er-Schritten, mit Anzeige, auch bei gesperrtem Bildschirm |
| Tasten für Wiedergabe, Stopp, vor, zurück | steuern das Programm, das gerade spielt (MPRIS: Browser, Spotify, VLC …), auch bei gesperrtem Bildschirm |
| Zwei Finger auf dem Touchpad auseinander | gehen an das Programm unter dem Zeiger, zum Beispiel Zoomen im Browser |

**Lucyna Shot** ist ein eigenes Programm aus der Lucyna-Suite und steht neben `wmshot`, das Vorgabe bleibt. Einzeln installieren: im Ordner der Suite `./install.sh --nur-shot`. Beide Tasten stehen in WPrefs → Tastenkürzel. Lucyna Shot sieht hier aus wie Window Maker und nimmt Farben und Schrift vom gewählten Theme, auch bei einem Wechsel im laufenden Fenster (dafür schreibt Window Maker `~/.config/wmaker-alya/theme.ini`). Abschalten: Lucyna Shot → Einstellungen, Seite für das Aussehen.

Bildschirmfotos landen in `~/Bilder/Bildschirmfotos` und in der Zwischenablage. Nach Druck oder Super+Umschalt+S zeigt
`wmshot` das Bild: markieren (Stift, Textmarker, Linie, Pfeil, Rechteck, Ellipse, Text, Nummern), verpixeln, zuschneiden,
kopieren, speichern. „Neues Foto…“ oder „Bildschirmfoto“ im Programmmenü nimmt auch mit Verzögerung und Mauszeiger auf.
Tasten: Strg+S, Strg+C, Strg+Z, Strg+Umschalt+Z, Esc. Es nimmt die Farben des gewählten Themes an.
„Speichern unter…“ zeigt Orte, Geräte (mit ihrem Namen) und Ordner zum Anklicken und legt neue Ordner an; leere Ordner alter
Laufwerke, die nur eine Nummer als Namen haben, bleiben in `/mnt`, `/media` und `/run/media` ausgeblendet; mit „Neue Bildschirmfotos immer hier speichern“
landet von da an alles dort (fehlt der Ordner, etwa auf einem abgezogenen Stick, gilt wieder der übliche).
Abschalten: WPrefs → Sonstiges (`ScreenshotWindow = No`). Alle Kürzel: WPrefs → Tastenkürzel.

Einstellungen stehen wie beim Original in `~/GNUstep/Defaults/WindowMaker` (Tasten, Farben, Schriften);
Änderungen wirken sofort. Dock und Arbeitsflächen: `WMState`. Eigenes Menü: `WMRootMenu`.
**Achtung:** Das sind dieselben Dateien wie beim X11-Window-Maker. Mit `WMAKER_USER_ROOT=ORDNER` bleiben sie getrennt.

## Hintergrundbilder

Eingebaut, ohne `wmsetbg`: Hauptmenü → Erscheinungsbild → Hintergrundbild. Bilder werden in `~/Bilder`
(auch `Wallpapers`), `~/GNUstep/Library/WindowMaker/Backgrounds` und den Systemordnern gesucht.
Der Wähler zeigt die Ordner einzeln und hat ein Suchfeld.
Weitere Ordner: `WallpaperPath = ("~/Fotos");` in der Einstellungsdatei. Auch per Befehl:

    wmaker-alya --set-wallpaper bild.jpg --mode fill --workspace 2

Wechseln von selbst: im Wähler den Ordner öffnen und unten bei „Wechseln“ alle 5 bis 60 Minuten wählen, der Reihe nach oder zufällig.
Arbeitsflächen mit eigenem Bild behalten es.
Das Fenster lässt sich an der Titelleiste verschieben.

## Themes

Alle 5 Themes und 36 Styles des Originals samt Wallpaper: Hauptmenü → Erscheinungsbild.
Dazu kommen unter Styles **Catppuccin** (Latte, Frappe, Macchiato, Mocha; Akzent Mauve) und unter Themes **Weihnachten** und **Matrix** mit eigenem Bild.
Weitere Weihnachtsbilder stehen unter Erscheinungsbild → Hintergrundbild… zur Wahl.
Einstellungen, Sperre, Meldungen und die anderen Fenster nehmen die Farben des Themes an; ist es fast schwarz, werden Flächen, Kanten und Schrift dort etwas heller, damit alles lesbar bleibt.
Styles lassen das Hintergrundbild, wie es ist; Themes bringen ihr eigenes mit.
Eigene kommen nach `~/GNUstep/Library/WindowMaker/Themes` oder `Styles`.

## Eigene Sitzung

Nach der Installation steht „Window Maker Alya“ im Anmeldebildschirm zur Wahl.
Ohne Anmeldebildschirm: von einer Textkonsole `wmaker-alya-session`. Meldungen stehen in
`~/.local/state/wmaker-alya.log`. Strg+Alt+F1…F12 wechselt die Konsole. Braucht logind (mit polkit) oder seatd.

## Anmeldebildschirm

`alya-wmaker-greetd` ist ein Anmeldebildschirm für greetd im Window-Maker-Stil. Er übernimmt Hintergrund, Farben, Schriften,
Bildschirme und Tastatur vom Desktop; was davon, steht in den Einstellungen unter „Anmeldebildschirm“.

    sudo alya-wmaker-greetd-setup --enable       # ab dem nächsten Neustart (mit doas genauso)
    sudo alya-wmaker-greetd-setup --undo         # bisherigen Login-Manager zurückholen

## Bildschirme, Maus und Tastatur

Alles in `~/GNUstep/Defaults/WindowMaker`, wirkt sofort:

    Screens = {
        "DP-1" = { Position = "0,0"; Mode = "2560x1440@144"; Primary = YES; };
        "eDP-1" = { Position = "2560,0"; Scale = "1.5"; };
        "HDMI-A-1" = { Disabled = YES; };
    };
    KeyboardLayout = de;  PointerSpeed = "0.2";  NaturalScroll = NO;  TapToClick = YES;

Außerdem wirken jetzt `FocusMode`, `RaiseDelay`, `IgnoreFocusClick`, `EdgeResistance`, `Attraction`,
`WindowSnapping`, `HotCorners`, `IconPosition` und `WindowPlacement` wie beim Original. Anders als dort ist
`WindowPlacement = center` voreingestellt: Neue Fenster öffnen in der Mitte, weitere leicht versetzt. Passwort-Abfragen
und andere kleine Dialoge öffnen bei jeder Einstellung in der Mitte, Dialoge eines Fensters über diesem.

Schubladen: Rechtsklick auf das oberste Dock-Symbol → „Schublade hinzufügen“, dann Symbole hineinziehen.

## Einstellungen (WPrefs) und Sperre

Hauptmenü → „Einstellungen…“, dort die Seite „Bildschirme“ (Auflösung, Bildwiederholrate, Skalierung, Anordnung mit der Maus).
Neue Bildschirmeinstellungen kommen nach 15 Sekunden ohne „Behalten“ von selbst zurück.
Das Suchfeld oben rechts findet jede Einstellung, auf Deutsch und Englisch.

- **Schriften:** Familie, Größe und Fettschrift, für alles auf einmal oder einzeln.
- **Terminal:** gilt für „Terminal“ im Hauptmenü, das Tastenkürzel und Programme, die ein Terminal brauchen. Ohne Wahl wird eins gesucht.
- **Dateimanager:** öffnet Ordner, USB-Sticks und „Im Ordner anzeigen“ aus Browsern und Steam. Gilt nur unter Window Maker, KDE und andere behalten ihren.
- **Dunkelmodus:** stellt Programme (GTK, Qt/KDE, Browser) auf dunkel oder hell. „Nicht festlegen“ lässt alles, wie es ist.

Sperren: Hauptmenü, Super+L, nach `LockAfter` Minuten ohne Eingabe, `SaverLockAfter` Minuten nach dem Start des Schoners (ab Werk 5, `now` = sofort, 0 = nie), vor dem Ruhezustand (`LockOnSleep`) und mit `loginctl lock-session`.
Das Passwort prüft PAM (Dienst `wmaker-alya`, sonst `system-auth`, `common-auth` oder `login`).

**Bildschirmschoner** (eigene Seite in den Einstellungen): Sternenfeld, Röhren, LED-Uhr, Sternennacht (nach dem Windows-Schoner „Starry Night“) oder Matrix (fallende grüne Zeichen), ab Werk aus. Er läuft auch über der Sperre: `SaverWhenLocked` Minuten nach dem Sperren ohne Eingabe (ab Werk 5, 0 = wie sonst), auch wenn er sonst aus ist. Solange Musik, ein Film oder ein Stream läuft (auch auf einer anderen Arbeitsfläche), starten weder Schoner noch Sperre, und der Monitor bleibt an; nach Pause oder Ende zählt die Zeit neu. Von Hand geht beides jederzeit.

## Meldungen, Zwischenablage, Sitzung

- **Meldungen** von Programmen erscheinen neben dem Dock. Verlauf und „Nicht stören“: Hauptmenü → Meldungen. Während ein Spiel den
  Bildschirm füllt, kommt nur Dringendes, über der Sperre nichts.
- **Zwischenablage:** Die letzten 20 Texte und Bilder, nur im Arbeitsspeicher. Was ein Passwortmanager als geheim kennzeichnet, fehlt darin.
- **Abmelden, Bereitschaft, Neu starten, Ausschalten:** Hauptmenü → Beenden. Alles außer der Bereitschaft fragt nach. Läuft Window Maker
  im Fenster eines anderen Desktops, steht dort nur Abmelden. Im eigenen Menü (`WMRootMenu`) heißt der Befehl `POWER_MENU`.
- **Sitzung:** Haken „Sitzung speichern“ in dieser Rückfrage. Beim nächsten Start kommen die Programme wieder, jedes Fenster auf
  seinen Bildschirm, seine Arbeitsfläche und seinen Platz. Was darin geöffnet war, stellt nur das Programm selbst wieder her.

Alles davon lässt sich unter „Meldungen und Anzeigen“ und „Arbeitsflächen“ abschalten.

- **Monitor ausschalten:** WPrefs → Bildschirmschoner, Haken „Monitor ausschalten nach“ (ab Werk aus). Maus, Taste oder Klick wecken ihn.
- **Anwendungsstarter** (Super+Leertaste): findet Programme nach Namen und Zweck („browser“), zuletzt benutzte stehen oben; was kein Programm ist, aber ein
  Befehl, führt er aus. Das Original kennt ihn nicht: WPrefs → Dock, Clip und Icons schaltet ihn ab.
- **AppImages:** `alya-appimage add DATEI`, Doppelklick im Dateimanager oder „AppImages“ im Starter. Die Datei kommt nach `~/Applications` und steht sofort im
  Anwendungsstarter und im Menü. Auch von GitHub, dann mit Updates. Die nötigen Pakete (FUSE 2) holt der Installer.
- **NVIDIA** (auf echter Hardware noch ungetestet): Der Installer erkennt die Karte und stellt den Treiber passend ein (Speicherverbrauch, Bildausgabe,
  Ruhezustand). Fehlt der Treiber, nennt er den Befehl dafür. Von Hand: `sudo alya-wmaker-nvidia-setup`, zurück mit `--undo`. Bei zwei Grafikchips nimmt
  Window Maker den, an dem der Monitor hängt; Programme, die die schnelle Karte wünschen (z. B. Steam), starten auf der NVIDIA-Karte.
- **Passwortfenster:** Braucht ein Programm root-Rechte (`pkexec`, Paketverwaltung), fragt ein Fenster nach dem Passwort. Window Maker startet dafür den
  polkit-Agenten, der installiert ist; einen anderen nennt `WMAKER_POLKIT_AGENT`.
- **USB-Sticks, Speicherkarten, externe Platten:** Beim Einstecken erscheint ganz unten im Dock eine Dockapp (`wmvolume`) und verschwindet danach wieder. Klick öffnet, der Knopf in der Ecke wirft aus, Rechtsklick
  zeigt alles einzeln. „Kann jetzt abgezogen werden“ kommt erst, wenn alles geschrieben ist. Abschalten: WPrefs → Dock, Clip und Icons.
- **Schlüsselbund fragt nach jeder Anmeldung:** Der Installer lässt gnome-keyring mit dem Anmeldepasswort entsperren, auch wenn dein bisheriger
  Anmeldebildschirm bleibt (greetd, SDDM, LightDM, ly, Textkonsole). Von Hand: `sudo alya-wmaker-greetd-setup --keyring`, zurück mit `--keyring-weg`.
  Window Maker meldet sich beim Start beim Schlüsselbund, sonst beendet der sich nach zwei Minuten und das nächste Programm fragt doch.
  Ändert man das Anmeldepasswort mit `passwd`, zieht der Schlüsselbund mit (Eintrag in `/etc/pam.d/passwd`). Passen beide nicht mehr zusammen,
  hilft Seahorse, auf Gentoo mit den Alya-Programmen auch `alya-schluesselbund`.
- **KWallet (KDE daneben installiert)** wird genauso mit entsperrt. Dafür muss das Paket `kwallet-pam` da sein, die Brieftasche „kdewallet“ heißen und dasselbe
  Passwort haben wie die Anmeldung. `passwd` ändert sie nicht mit, das geht im Programm KWalletManager. Bei automatischer Anmeldung ohne Passwort fragt sie immer.
- **Externe Monitore** anstecken und abstecken im Betrieb: Ein neuer steht rechts neben den anderen, bis WPrefs → Bildschirme etwas anderes sagt.
  Beim Abstecken kommen seine Fenster herüber, beim Anstecken kehren sie zurück, außer man hat sie inzwischen bewegt. Dock und Clip stehen auf dem
  Hauptbildschirm; ist keiner festgelegt, ist das der größte. Laptop zugeklappt: Ist ein externer Monitor da, geht nur das Panel aus.
  Es werden nur Anschlüsse der Grafikkarte benutzt, auf der Window Maker läuft. Bei Laptops mit zwei Karten hängt HDMI manchmal an der anderen;
  `WMAKER_DRM_DEVICE=/dev/dri/cardN` wählt die Karte, beide zugleich geht nicht.
- **Clip:** Symbole am Clip gehören zu ihrer Arbeitsfläche, per Rechtsklick auch zu allen. Rechtsklick auf den Clip: „Clip von selbst aufklappen“.
- **Leisten und Starter** anderer Programme (Waybar, fuzzel …, wlr-layer-shell) laufen. Dock, Clip und Fenster machen einer Leiste Platz.
  Was eine Leiste über andere Protokolle von sway oder Hyprland abfragt (Arbeitsflächen, Fensterliste), bleibt leer.

## Dockapps

- **wmclock:** Klick öffnet einen Monatskalender mit Kalenderwochen. Pfeile oben, Mausrad und Pfeiltasten blättern (hoch und runter: ein Jahr), ein Klick auf den Monatsnamen führt zu heute.
- **wmmoon:** der Mond, wie er heute steht, darunter der beleuchtete Teil in Prozent und `+` (nimmt zu) oder `-` (nimmt ab). Klick öffnet den Monat mit allen Phasen, dem nächsten Vollmond und Neumond;
  Pfeile, Mausrad und Pfeiltasten blättern wie beim Kalender. Im Menü (Rechtsklick) stehen „Südhalbkugel“ und „Sterne funkeln“. Alles ist aus dem Datum berechnet, ohne Internet; die Zeiten stimmen auf etwa eine Viertelstunde.
  Zweiter Klick, Klick daneben oder Esc schließt ihn. Mit `-exe BEFEHL` startet der Klick stattdessen dieses Programm.
- **wmweather:** das Wetter als kleines bewegtes Bild, darunter die Temperatur. Rechtsklick → „Stadt oder Ort eingeben…“: Name, Postleitzahl oder Koordinaten, Eingabetaste sucht, noch einmal Eingabetaste übernimmt.
  Unter dem Himmel steht, je nach Einwohnerzahl, ein einzelnes Haus, ein Dorf mit Kirche, eine Kleinstadt, eine Großstadt oder eine Millionenstadt mit Fernsehturm; Lichter gehen an und aus, Autos fahren. Ohne bekannte Einwohnerzahl (auch bei Koordinaten) ist es das Haus.
  Klick öffnet die nächsten fünf Tage. Im Menü stehen auch „Animationen testen“ (alle 13, auch bei Nacht oder nacheinander; das Mausrad blättert), „Ortsgröße testen“, „Fahrenheit“ und „Animation“. Beim Testen steht „TEST“ statt der Temperatur.
  Die Daten kommen alle 15 Minuten von Open-Meteo.com (ohne Konto, braucht `curl` oder `wget`). Gesendet wird nur die auf etwa einen Kilometer gerundete Position, beim Suchen der eingetippte Name. Ohne Ort fragt das Programm nichts ab.
- **wmchibi:** eine Pixel-Begleiterin am Schreibtisch, die tippt, liest, nachdenkt, sich streckt und nachts schläft. Ein Linksklick lässt sie jubeln, ein Rechtsklick öffnet das Menü (ein Mittelklick auch, für ältere Versionen von Window Maker Alya). Darin
  stehen „Figur“ (Alya, Elfin, Elfin Deus Ex, Elfin Weihnachten, Elfin Panzerhaube ohne und mit Brille, dazu alle fünf mit dunklerer Haut), „Szene“ (passend, Büro, Bunker, Winter, Blade Runner, Night City, KV-1), „Gesicht“ (von selbst wechselnd oder fest: fröhlich, knifflig, stolz, genervt, verlegen …), „Animation“ und „Beenden“ (der Platz im Dock bleibt, ein Doppelklick darauf startet sie wieder; ganz entfernen: Strg+Rechtsklick → „Beenden und entfernen“). Sie läuft für sich und zeigt nichts vom Rechner an; alles ist gezeichnet, ohne Bilddateien.
- **wmwireless:** oben WLAN (NetworkManager), unten Bluetooth (BlueZ). Klick auf WLAN öffnet ein Fenster mit allen Netzen in Reichweite
  und einem Feld für das Passwort, Rechtsklick das kurze Menü. Klick auf Bluetooth öffnet dessen Menü: Geräte verbinden und koppeln.
  Läuft NetworkManager nicht, nennt das Fenster die nötigen Befehle. Das Fenster allein: `wmwireless -w`.
  Beenden: Strg+Rechtsklick. Firmennetze mit Benutzername richtet man einmal mit `nmtui` ein.
- **wmsound:** oben Lautstärke, unten Mikrofon. Mausrad ändert, Mittelklick schaltet stumm, Rechtsklick wählt das Gerät, Klick öffnet das Fenster:
  Ausgabe, Mikrofon und jedes Programm einzeln, auch auf ein anderes Gerät gelegt. Braucht PipeWire mit WirePlumber, egal ob systemd oder OpenRC.
  Das Fenster allein: `wmsound -w`, Liste im Terminal: `wmsound -x`. Kartenprofile (etwa HDMI 5.1) stellt es nicht um. Beenden: Strg+Rechtsklick.
- **wmram:** belegter Arbeitsspeicher als RAM-Riegel. Die acht Chips füllen sich nacheinander: blau, ab 75 % orange, ab 90 % rot. Klick wechselt zwischen GB und Prozent.
  Der Dateicache zählt nicht als belegt. `wmram -p` startet mit Prozent.
- **wmgpu:** Grafikkarte mit Lüfter, der ab 10 % Last läuft und mit der Last schneller wird. Der Ring zeigt die Auslastung, die Balken Grafikspeicher (M) und Temperatur (T).
  Klick wechselt die Zahl darunter. Liest die Werte von amdgpu; mit NVIDIA und Intel bleibt die Anzeige leer.
- **wmdisk:** offene Festplatte. Der Ring zeigt, wie voll sie ist, Arm und Lämpchen, dass gelesen oder geschrieben wird. Klick wechselt zwischen freiem Platz, Prozent und
  Geschwindigkeit, Mittelklick zeigt das nächste Laufwerk. Netzlaufwerke zeigt es nicht.
- **wmtemp:** Temperatur von Prozessor, Grafikkarte und SSD als Digitalanzeige mit Leuchtbalken; wird es zu heiß, pulsieren sie. Klick zeigt den nächsten Fühler.
- **wmtape:** Kassettendeck für das laufende Musik- oder Videoprogramm (MPRIS) mit Zurück, Pause und Weiter. Das Band wandert mit dem Titel von einer Spule zur anderen.
- **wmwalk:** dasselbe als Walkman: Die Kassette steht hochkant hinter dem Fenster, die Tasten liegen rechts, der Titel läuft mit Fortschrittsbalken über ein LCD-Feld. Beide gehen auch nebeneinander.
- **wmamp:** dasselbe im Stil der Player aus den Neunzigern (Winamp): grüne Laufzeit, Titel als Laufschrift, graue Tasten. Die Balken zeigen den echten Ton der Lautsprecher, auch von anderen Programmen (`pw-record` oder `parec` von PipeWire);
  es hört nur zu, solange Musik läuft und „Animation“ an ist, und speichert nichts. Im Menü (Rechtsklick) stehen „Aktuelle Zeit“ (wo man gerade ist) und „Restzeit“ (wie lange es noch läuft); ein Klick auf die Anzeige wechselt ebenso.
- Bei diesen sechsen öffnet Rechtsklick ein Menü, in dem sich „Animation“ abschalten lässt; das bleibt gespeichert. Auch eingeschaltet steht alles still, solange nichts passiert.
- **wmbright:** Helligkeit des Laptop-Bildschirms. Mausrad in 5er-Schritten oder Klick in den Balken, nie unter 1 %. Geht ohne root über logind oder elogind.
  Externe Monitore regelt es nicht; ohne Hintergrundbeleuchtung bleibt die Anzeige dunkel.
- **wmacpi:** Links- oder Rechtsklick öffnet die Energieprofile (power-profiles-daemon); es ändert sie nie von selbst, Mittelklick zeigt den nächsten Akku. Warnt bei 10 und 5 %. Im selben Menü
  lässt sich „Laufschrift dauernd“ abschalten, das spart Strom: Der Text läuft dann nur, wenn sich etwas ändert, unter dem Mauszeiger und bei fast leerem Akku
  (`-c` ändert das, `-q` schaltet es aus).

Hauptmenü → Dockapps schaltet sie an und aus; Rechtsklick auf eine Dockapp → „Beenden und entfernen“
(bei Systemtray, Lautstärke, Akku, Grafikkarte, Festplatte, Temperatur und Musik Strg+Rechtsklick, weil sie den Rechtsklick selbst brauchen).

Zum Umsortieren eine Dockapp einfach mit der linken Maustaste an die gewünschte Stelle ziehen; ein Klick ohne Ziehen wirkt wie immer.
Regler und Knöpfe (Lautstärke, Helligkeit, Kassettentasten, Pfeile im Systemtray) behalten die Maus: dort daneben, am Rand oder mit Alt anfassen.
Die Dockapp für USB-Sticks bleibt immer ganz unten. Lässt man eine Dockapp außerhalb des Docks los, läuft sie als loses Symbol weiter und lässt sich zurückziehen.

X11-Programme zeichnen auf skalierten Bildschirmen selbst und scharf, mit einer gemeinsamen Skalierung, der größten aller
Bildschirme. Sehr alte Programme bleiben dann klein: WPrefs → Sonstiges schaltet auf Vergrößern um.

## Bildschirm übertragen

Discord, Browser und OBS übertragen über `xdg-desktop-portal-wlr`. Window Maker fragt, welcher Bildschirm oder welches Fenster
es sein soll. Solange übertragen wird, steht im Hauptmenü ganz oben „Bildschirmübertragung beenden“.

## Spiele

Bei mehreren Bildschirmen öffnet ein Spiel dort, wo es selbst hinwill, sonst auf dem Hauptbildschirm. Die Monitorwahl im Spiel wirkt auch im Vollbild;
von Hand geht es im Fenstermenü (Strg+Esc) → „Auf Bildschirm“.

Vollbildspiele gehen ohne Umweg auf den Bildschirm. Auf Wunsch folgt die Bildwiederholrate dem Spiel (FreeSync,
Einstellung `AdaptiveSync`). Mauszeiger ohne Beschleunigung: `PointerFlat`.

## Autostart und Tray

Window Maker startet beim Anmelden auch die Autostart-Programme des Systems (`/etc/xdg/autostart`, `~/.config/autostart`),
etwa den CachyOS-Updater, aber nichts, was nur für KDE oder GNOME gedacht ist. Ein Programm abstellen: gleichnamige Datei mit
`Hidden=true` in `~/.config/autostart`. Ganz abschalten: WPrefs → Dock, Clip und Icons (`XdgAutostart = NO`).
`wmsystemtray` zeigt Symbole nach dem heutigen Verfahren (StatusNotifier) und nach dem alten von X11 (XEmbed), das zum Beispiel
Java-Programme benutzen. Ohne diese Dockapp gibt es kein Tray.

## Was fehlt

- NVIDIA-Grafik ist eingebaut, aber nie auf echter Hardware geprüft. Ein Monitor an einer zweiten Grafikkarte geht nicht.
- WLAN braucht NetworkManager; iwd allein wird nur erklärt, nicht unterstützt.
- Viele Dockapps von dockapps.net sind nicht nachgebaut.
- Im Fenster-Modus öffnen sich Programme mit nur einer Instanz (Browser, Vesktop) im äußeren Desktop, wenn sie
  dort schon laufen. Window Maker weist darauf hin; dort beenden, dann öffnen sie sich hier.

## Tests

    cargo test
    python3 tests/behaviour.py ORDNER            # unsichtbar, eigener HOME, Bilder landen in ORDNER
    python3 tests/screens.py ORDNER              # Monitore, Skalierung, Schubladen, X11
    python3 tests/video_time.py ORDNER           # Uhr von wmamp bei Videos: Stunden, Restzeit, Tempo, Livestream
    python3 tests/cpu_rows.py ORDNER             # wmcpuwatch mit 4 bis 64 Threads
    python3 tests/file_manager.py ORDNER         # Dateimanager in WPrefs wählen
    python3 tests/clock_calendar.py ORDNER       # Kalender von wmclock
    python3 tests/lucyna_shot.py ORDNER [PROGRAMM]  # Tasten für Lucyna Shot
    python3 tests/wmweather.py ORDNER            # Wetter mit nachgestelltem Server: Ort, Menü, Tests, offline
    python3 tests/wmmoon.py ORDNER               # Mondphasen zu festen Zeiten, Monat, Menü
    python3 tests/wmchibi.py ORDNER              # Pixel-Begleiterin: Bewegung, jede Figur und Szene im Menü
    python3 tests/wprefs_theme.py ORDNER         # WPrefs in dunklen und hellen Themes
    python3 tests/theme_windows.py ORDNER        # alle anderen Fenster im Theme
    python3 tests/dock_order.py ORDNER           # Dockapps, Symbole und Schubladen im Dock umsortieren
    python3 tests/dockapps.py ORDNER             # wmgpu, wmdisk, wmtemp, wmtape, wmwalk, wmamp
    python3 tests/extras.py ORDNER               # WPrefs, Sperre, Dockapps, Tray-Menü
    python3 tests/xtray.py ORDNER                # Autostart, altes X11-Tray mit einem Java-Programm (braucht ein JDK)
    python3 tests/dauerlauf.py ORDNER 420 1      # zufällige Bedienung, Sperre, RAM; Sekunden und Startwert
    python3 tests/wallpaper.py ORDNER            # Hintergrundwähler
    python3 tests/wmshot.py ORDNER               # Fenster für Bildschirmfotos
    python3 tests/alltag.py ORDNER               # Bildschirmfoto, Meldungen, Sitzung, Schoner, WLAN, Akku …
    python3 tests/idle.py ORDNER                 # Ruhe im Leerlauf, Medientasten, Touchpad-Gesten
    python3 tests/fullscreen_key.py ORDNER       # Super+F
    python3 tests/locked_saver.py ORDNER         # Schoner einige Minuten nach Super+L
    python3 tests/clip_room.py ORDNER            # Platz für den Clip freihalten
    python3 tests/super_keys.py ORDNER           # Super+Q, Super+E und Umstellen in WPrefs
    python3 tests/installer.py ORDNER            # Installer-Fenster mit nachgestelltem sudo
    python3 tests/apps.py ORDNER LISTE           # öffnen sich installierte Programme?

## Lizenz

GPL-2.0-or-later (siehe COPYING), Originalautoren in AUTHORS.windowmaker und AUTHORS.dockapps. Abweichend:
wmcpuwatch GPL-3.0-or-later, wmacpi GPL-2.0-only, wmarchup MIT.
