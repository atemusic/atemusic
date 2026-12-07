# atemusic

[English](README.md) · [Español](README.es.md) · **Français** · [Deutsch](README.de.md) · [Русский](README.ru.md) · [Português](README.pt.md)

![atemusic](docs/screenshot.png)

Un lecteur Apple Music **natif** pour Linux, écrit en Rust avec GTK4 et libadwaita. Sans Electron et sans navigateur intégré.

## Fonctionnalités

- Lit votre Bibliothèque et tout le catalogue d'Apple Music (AAC 256 kbit/s).
- Recherche de titres, d'albums, d'artistes et de playlists.
- Bibliothèque, ajouts récents, accueil, création de playlists et ajout de titres ou d'albums à la Bibliothèque.
- File d'attente « À suivre » visible et modifiable, avec « Aller à l'album » depuis n'importe quel titre.
- « Créer une station » à partir d'un titre, d'un artiste ou d'un album, comme dans Apple Music.
- Intégration au bureau via MPRIS (commandes multimédia de GNOME et touches multimédia).
- Podcasts (RSS).
- Radios Internet, avec l'annuaire de [radio-browser.info](https://www.radio-browser.info/).
- Interface en espagnol, anglais, français, allemand, russe et portugais ; elle suit la langue de votre compte Apple et peut être changée depuis le menu du profil.
- Cache local pour un démarrage et une navigation rapides.

Objectif de consommation : environ 110 MiB de RAM pendant la lecture, dont environ 76 MiB pour le CDM Widevine.

## Prérequis

- **Un abonnement payant à Apple Music.** atemusic est inutilisable sans lui.
- Linux x86_64. Développé et testé sous Ubuntu.
- GTK ≥ 4.14, libadwaita ≥ 1.5, PipeWire et D-Bus.
- **Le CDM Widevine (`libwidevinecdm.so`)**, qui n'est pas inclus. atemusic utilise celui que vous avez déjà installé avec Google Chrome (ou celui que Firefox télécharge lorsque vous activez les DRM). Vous pouvez aussi indiquer le chemin avec `ATEMUSIC_WIDEVINE_PATH`.
- Pour compiler : Rust stable et les fichiers d'en-tête de développement de GTK4, libadwaita, PipeWire et D-Bus.

## Télécharger

Téléchargez `atemusic-x86_64.AppImage` depuis la [dernière version](https://github.com/atemusic/atemusic/releases/latest) et lancez-le :

```sh
chmod +x atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage --install     # ajoute l'entrée au menu
./atemusic-x86_64.AppImage --uninstall   # la supprime
```

Prérequis : Linux x86_64 avec une distribution de 2024 ou plus récente (Ubuntu 24.04, Debian 13, Fedora 40…), PipeWire, Google Chrome (pour le CDM Widevine) et, sur certaines distributions, `libfuse2`.

## Compiler depuis les sources

Nécessite GTK ≥ 4.14 et libadwaita ≥ 1.5.

```sh
cargo build --release -p app
./packaging/install.sh            # installe dans ~/.local (sans sudo)
./packaging/install.sh --check    # vérifie seulement les prérequis
./packaging/install.sh --uninstall
```

L'installateur copie le binaire dans `~/.local/bin`, ainsi que le fichier `.desktop` et l'icône dans `~/.local/share`. `packaging/make-dist.sh` génère une archive tarball avec le même contenu.

## Traductions

Les textes de l'interface se trouvent dans `crates/i18n/locales/<langue>/atemusic.ftl` (format [Fluent](https://projectfluent.org/)), un par langue (`es`, `en`, `fr`, `de`, `ru`, `pt`), et sont intégrés au binaire. L'espagnol est la référence pour le sens et l'anglais est la langue de repli.

Les traductions en français, allemand, russe et portugais ont été faites par une IA ; il y a donc sûrement des formulations perfectibles : les corrections de locuteurs natifs sont les bienvenues sous forme de PR. Il suffit de modifier le fichier `.ftl` de votre langue ; `cargo test -p i18n` vérifie qu'aucun texte ne manque et qu'aucune variable n'a changé.

Ce README est disponible dans d'autres langues (voir les liens en haut). Les versions française, allemande, russe et portugaise ont été traduites par une IA ; le README en anglais fait référence.

## État

Il s'agit d'un projet personnel en développement actif. Les décisions de conception et les plans de chaque phase se trouvent dans [`docs/plans/`](docs/plans/).

## Mentions légales

- atemusic est un projet indépendant et **n'est ni affilié, ni approuvé, ni parrainé par Apple Inc. ou Google LLC**. Apple Music est une marque d'Apple Inc. ; Widevine est une marque de Google LLC.
- Il **se contente de lire** le contenu auquel votre abonnement vous donne déjà accès. Il ne télécharge pas, n'enregistre pas d'audio déchiffré et ne redistribue aucun contenu.
- Il n'inclut ni ne redistribue le CDM Widevine ni aucune clé. Il utilise le composant déjà installé sur votre système, comme un navigateur.
- Il utilise des API non documentées d'Apple, qui peuvent changer ou cesser de fonctionner sans préavis. L'utilisation de clients non officiels peut contrevenir aux conditions d'utilisation d'Apple : c'est à vous de décider si vous l'utilisez, et vous en assumez la responsabilité.
- Sans but lucratif.

## Licence

[MIT](LICENSE).
