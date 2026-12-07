# atemusic

[English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · **Deutsch** · [Русский](README.ru.md) · [Português](README.pt.md)

![atemusic](docs/screenshot.png)

Ein **nativer** Apple-Music-Player für Linux, geschrieben in Rust mit GTK4 und libadwaita. Ohne Electron und ohne eingebetteten Browser.

## Funktionen

- Spielt deine Mediathek und den gesamten Apple-Music-Katalog ab (AAC 256 kbit/s).
- Suche nach Titeln, Alben, Künstlern und Playlists.
- Mediathek, Zuletzt hinzugefügt, Start, Playlists erstellen und Titel oder Alben zur Mediathek hinzufügen.
- Sichtbare, bearbeitbare Warteschlange „Als Nächstes“, mit „Zum Album“ bei jedem Titel.
- „Sender erstellen“ aus einem Titel, einem Künstler oder einem Album, wie in Apple Music.
- Desktop-Integration über MPRIS (GNOME-Mediensteuerung und Medientasten).
- Podcasts (RSS).
- Internetradio mit dem Verzeichnis von [radio-browser.info](https://www.radio-browser.info/).
- Oberfläche auf Spanisch, Englisch, Französisch, Deutsch, Russisch und Portugiesisch; sie folgt der Sprache deines Apple-Kontos und lässt sich im Profilmenü ändern.
- Lokaler Cache für schnellen Start und flotte Navigation.

Ressourcenziel: etwa 110 MiB RAM während der Wiedergabe, davon rund 76 MiB für das Widevine-CDM.

## Voraussetzungen

- **Ein kostenpflichtiges Apple-Music-Abonnement.** Ohne eines ist atemusic nutzlos.
- Linux x86_64. Entwickelt und getestet unter Ubuntu.
- GTK ≥ 4.14, libadwaita ≥ 1.5, PipeWire und D-Bus.
- **Das Widevine-CDM (`libwidevinecdm.so`)**, das nicht enthalten ist. atemusic verwendet das CDM, das du bereits mit Google Chrome installiert hast (oder das, das Firefox beim Aktivieren von DRM herunterlädt). Den Pfad kannst du auch mit `ATEMUSIC_WIDEVINE_PATH` angeben.
- Zum Kompilieren: stabiles Rust und die Entwicklungs-Header von GTK4, libadwaita, PipeWire und D-Bus.

## Herunterladen

Lade `atemusic-x86_64.AppImage` vom [neuesten Release](https://github.com/atemusic/atemusic/releases/latest) herunter und starte es:

```sh
chmod +x atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage --install     # fügt den Menüeintrag hinzu
./atemusic-x86_64.AppImage --uninstall   # entfernt ihn
```

Voraussetzungen: Linux x86_64 mit einer Distribution von 2024 oder neuer (Ubuntu 24.04, Debian 13, Fedora 40 …), PipeWire, Google Chrome (für das Widevine-CDM) und bei manchen Distributionen `libfuse2`.

## Aus dem Quellcode kompilieren

Benötigt GTK ≥ 4.14 und libadwaita ≥ 1.5.

```sh
cargo build --release -p app
./packaging/install.sh            # installiert nach ~/.local (ohne sudo)
./packaging/install.sh --check    # prüft nur die Voraussetzungen
./packaging/install.sh --uninstall
```

Das Installationsskript kopiert die Binärdatei nach `~/.local/bin` sowie die `.desktop`-Datei und das Icon nach `~/.local/share`. `packaging/make-dist.sh` erzeugt ein Tarball mit demselben Inhalt.

## Übersetzungen

Die Texte der Oberfläche liegen in `crates/i18n/locales/<Sprache>/atemusic.ftl` (Format [Fluent](https://projectfluent.org/)), eine Datei pro Sprache (`es`, `en`, `fr`, `de`, `ru`, `pt`), und sind in die Binärdatei eingebettet. Spanisch ist die Referenz für die Bedeutung, Englisch die Ausweichsprache.

Die Übersetzungen ins Französische, Deutsche, Russische und Portugiesische stammen von einer KI, daher gibt es sicher Formulierungen, die sich verbessern lassen: Korrekturen von Muttersprachlern sind als PR willkommen. Bearbeite einfach die `.ftl`-Datei deiner Sprache; `cargo test -p i18n` prüft, dass kein Text fehlt und sich keine Variablen geändert haben.

Diese README ist in weiteren Sprachen verfügbar (siehe die Links ganz oben). Die französische, deutsche, russische und portugiesische Fassung wurden von einer KI übersetzt; maßgeblich ist die englische README.

## Status

Dies ist ein privates Projekt in aktiver Entwicklung. Die Designentscheidungen und die Pläne zu jeder Phase liegen in [`docs/plans/`](docs/plans/).

## Rechtlicher Hinweis

- atemusic ist ein unabhängiges Projekt und **steht in keiner Verbindung zu Apple Inc. oder Google LLC und wird weder von ihnen unterstützt noch gesponsert**. Apple Music ist eine Marke von Apple Inc.; Widevine ist eine Marke von Google LLC.
- Es **spielt nur ab**, was dein Abonnement dir ohnehin zugänglich macht. Es lädt nichts herunter, speichert kein entschlüsseltes Audio und verbreitet keine Inhalte weiter.
- Es enthält und verbreitet weder das Widevine-CDM noch irgendeinen Schlüssel. Es verwendet die Komponente, die bereits auf deinem System installiert ist, genau wie ein Browser.
- Es nutzt nicht dokumentierte Apple-APIs, die sich ohne Vorankündigung ändern oder nicht mehr funktionieren können. Die Nutzung inoffizieller Clients kann gegen die Nutzungsbedingungen von Apple verstoßen: Du entscheidest, ob du es verwendest, und trägst die Verantwortung dafür.
- Nicht kommerziell.

## Lizenz

[MIT](LICENSE).
