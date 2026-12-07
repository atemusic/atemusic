# atemusic

[English](README.md) · **Español** · [Français](README.fr.md) · [Deutsch](README.de.md) · [Русский](README.ru.md) · [Português](README.pt.md)

![atemusic](docs/screenshot.png)

Reproductor **nativo** de Apple Music para Linux, escrito en Rust con GTK4 y libadwaita. Sin Electron y sin navegador embebido.

## Qué hace

- Reproduce tu biblioteca y todo el catálogo de Apple Music (AAC 256 kbps).
- Búsqueda de canciones, álbumes, artistas y playlists.
- Biblioteca, recientes, inicio, crear playlists y añadir canciones o álbumes a la colección.
- Cola visible y editable, con «Ir al álbum» desde cualquier canción.
- «Crear emisora» a partir de una canción, un artista o un álbum, como en Apple Music.
- Integración con el escritorio por MPRIS (controles de GNOME y teclas multimedia).
- Podcasts (RSS).
- Radios por internet, con el directorio de [radio-browser.info](https://www.radio-browser.info/).
- Interfaz en español, inglés, francés, alemán, ruso y portugués; elige el idioma de tu cuenta de Apple y se puede cambiar en el menú del perfil.
- Caché local para que el arranque y la navegación sean rápidos.

Objetivo de consumo: unos 110 MiB de RAM reproduciendo, de los que unos 76 MiB son del CDM de Widevine.

## Requisitos

- **Una suscripción de pago a Apple Music.** atemusic no sirve sin ella.
- Linux x86_64. Se desarrolla y prueba en Ubuntu.
- GTK ≥ 4.14, libadwaita ≥ 1.5, PipeWire y D-Bus.
- **El CDM de Widevine (`libwidevinecdm.so`)**, que no se incluye. atemusic usa el que ya tengas instalado con Google Chrome (o el que descarga Firefox al activar el DRM). También puedes indicar la ruta con `ATEMUSIC_WIDEVINE_PATH`.
- Para compilar: Rust estable y las cabeceras de desarrollo de GTK4, libadwaita, PipeWire y D-Bus.

## Descargar

Descarga `atemusic-x86_64.AppImage` desde la [última release](https://github.com/atemusic/atemusic/releases/latest) y ejecútalo:

```sh
chmod +x atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage
./atemusic-x86_64.AppImage --install     # añade la entrada al menú
./atemusic-x86_64.AppImage --uninstall   # la quita
```

Requisitos: Linux x86_64 con una distribución de 2024 o posterior (Ubuntu 24.04, Debian 13, Fedora 40…), PipeWire, Google Chrome (para el CDM de Widevine) y, en algunas distribuciones, `libfuse2`.

## Compilar desde el código

Requiere GTK ≥ 4.14 y libadwaita ≥ 1.5.

```sh
cargo build --release -p app
./packaging/install.sh            # instala en ~/.local (sin sudo)
./packaging/install.sh --check    # solo comprueba los requisitos
./packaging/install.sh --uninstall
```

El instalador copia el binario en `~/.local/bin`, y el `.desktop` y el icono en `~/.local/share`. `packaging/make-dist.sh` genera un tarball con lo mismo.

## Traducciones

Los textos de la interfaz están en `crates/i18n/locales/<idioma>/atemusic.ftl` (formato [Fluent](https://projectfluent.org/)), uno por idioma (`es`, `en`, `fr`, `de`, `ru`, `pt`), y van incrustados en el binario. El español es la referencia de significado y el inglés el idioma de respaldo.

Las traducciones al francés, alemán, ruso y portugués las ha hecho una IA, así que seguro que hay frases mejorables: se agradecen correcciones de hablantes nativos por PR. Basta con editar el `.ftl` de tu idioma; `cargo test -p i18n` comprueba que no falte ningún texto ni cambien las variables.

## Estado

Es un proyecto personal en desarrollo activo. Las decisiones de diseño y los planes de cada fase están en [`docs/plans/`](docs/plans/).

## Aviso legal

- atemusic es un proyecto independiente y **no está afiliado, respaldado ni patrocinado por Apple Inc. ni por Google LLC**. Apple Music es una marca de Apple Inc.; Widevine es una marca de Google LLC.
- **Solo reproduce** contenido al que tu suscripción ya te da acceso. No descarga, no guarda audio descifrado y no redistribuye contenido.
- No incluye ni redistribuye el CDM de Widevine ni ninguna clave. Usa el componente que ya está instalado en tu sistema, igual que un navegador.
- Usa APIs no documentadas de Apple que pueden cambiar o dejar de funcionar sin aviso. Usar clientes no oficiales puede ir contra los términos de servicio de Apple: tú decides si lo usas y asumes la responsabilidad.
- Sin ánimo de lucro.

## Licencia

[MIT](LICENSE).
