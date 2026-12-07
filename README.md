# atemusic

**English** · [Español](README.es.md) · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md) · [Português](README.pt.md)

![atemusic](docs/screenshot.png)

A **native** Apple Music player for Linux, written in Rust with GTK4 and libadwaita. No Electron, no embedded browser.

## What it does

- Plays your Library and the entire Apple Music catalog (AAC 256 kbps).
- Search for songs, albums, artists and playlists.
- Library, Recently Added, Home, creating playlists and adding songs or albums to your Library.
- Visible, editable Up Next queue, with "Go to Album" from any song.
- "Create Station" from a song, an artist or an album, just like in Apple Music.
- Desktop integration through MPRIS (GNOME media controls and media keys).
- Podcasts (RSS).
- Internet radio, using the [radio-browser.info](https://www.radio-browser.info/) directory.
- Interface in Spanish, English, French, German, Russian and Portuguese; it follows your Apple account's language and can be changed from the profile menu.
- Local cache for fast startup and navigation.

Resource target: about 110 MiB of RAM while playing, of which about 76 MiB belong to the Widevine CDM.

## Requirements

- **A paid Apple Music subscription.** atemusic is useless without one.
- Linux x86_64. Developed and tested on Ubuntu.
- GTK ≥ 4.14, libadwaita ≥ 1.5, PipeWire and D-Bus.
- **The Widevine CDM (`libwidevinecdm.so`)**, which is not included. atemusic uses the one you already have installed with Google Chrome (or the one Firefox downloads when you enable DRM). You can also set the path with `ATEMUSIC_WIDEVINE_PATH`.
- To build: stable Rust and the development headers for GTK4, libadwaita, PipeWire and D-Bus.

## Download

Download `atemusic-x86_64.AppImage` from the [latest release](https://github.com/atemusic/atemusic/releases/latest) and run it:

```sh
chmod +x atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage --install     # adds the menu entry
./atemusic-x86_64.AppImage --uninstall   # removes it
```

Requirements: Linux x86_64 with a 2024 or later distribution (Ubuntu 24.04, Debian 13, Fedora 40…), PipeWire, Google Chrome (for the Widevine CDM) and, on some distributions, `libfuse2`.

## Build from source

Requires GTK ≥ 4.14 and libadwaita ≥ 1.5.

```sh
cargo build --release -p app
./packaging/install.sh            # installs to ~/.local (no sudo)
./packaging/install.sh --check    # only checks the requirements
./packaging/install.sh --uninstall
```

The installer copies the binary to `~/.local/bin`, and the `.desktop` file and icon to `~/.local/share`. `packaging/make-dist.sh` builds a tarball with the same contents.

## Translations

The interface strings live in `crates/i18n/locales/<language>/atemusic.ftl` ([Fluent](https://projectfluent.org/) format), one per language (`es`, `en`, `fr`, `de`, `ru`, `pt`), and are embedded in the binary. Spanish is the reference for meaning and English is the fallback language.

The French, German, Russian and Portuguese translations were made by an AI, so there are surely phrases that could be better: corrections from native speakers are welcome as PRs. Just edit the `.ftl` file for your language; `cargo test -p i18n` checks that no string is missing and no variable has changed.

This README is available in other languages (see the links at the top). The French, German, Russian and Portuguese versions were translated by an AI; the English README is the reference.

## Status

This is a personal project under active development. Design decisions and the plans for each phase are in [`docs/plans/`](docs/plans/).

## Legal notice

- atemusic is an independent project and is **not affiliated with, endorsed by or sponsored by Apple Inc. or Google LLC**. Apple Music is a trademark of Apple Inc.; Widevine is a trademark of Google LLC.
- It **only plays** content your subscription already gives you access to. It does not download, does not save decrypted audio and does not redistribute content.
- It does not include or redistribute the Widevine CDM or any key. It uses the component already installed on your system, just like a browser.
- It uses undocumented Apple APIs that may change or stop working without notice. Using unofficial clients may go against Apple's terms of service: you decide whether to use it and you take responsibility.
- Non-profit.

## License

[MIT](LICENSE).
