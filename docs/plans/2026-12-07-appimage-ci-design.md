# atemusic — AppImage con GitHub Actions

Fecha: 2026-12-07 · Estado: borrador para aprobación

## Intención

atemusic ya está publicado en GitHub (`atemusic/atemusic`), pero solo como código. Se quiere que cualquiera pueda descargarlo y usarlo sin compilar: **una AppImage generada por GitHub Actions cada vez que se actualiza GitHub**. De paso, la interfaz en español deja de mezclar idiomas y el README lleva una captura.

## Objetivos

- Workflow de GitHub Actions que, en cada push a `main`, compila, pasa los tests y publica una **Release** con `atemusic-x86_64.AppImage`.
- La AppImage funciona en distribuciones de 2024 en adelante (Ubuntu 24.04 LTS, Debian 13, Mint 22, Fedora 40…), no solo en Ubuntu 26.10.
- `atemusic --install` (dentro de la AppImage) crea la entrada del menú y el icono; `--uninstall` la quita.
- README con captura, sección «Descargar» (AppImage) y «Compilar» (lo de ahora).
- Barra lateral en español sin términos en inglés.

## No-objetivos

- Flatpak o Flathub (el sandbox impide leer el CDM de Chrome y la app difícilmente pasaría la revisión).
- ARM o arquitecturas que no sean x86_64.
- Probar el sonido en CI (no hay CDM).
- Actualizaciones automáticas dentro de la AppImage (zsync).
- Firmar la AppImage.

## Anti-objetivos

- Incluir `libwidevinecdm.so` en la AppImage o en la release.
- Que el workflow necesite secretos aparte del `GITHUB_TOKEN` automático.
- Que aparezca algo personal en la release (autor, rutas, email).

## Enfoques

1. **AppImage con `linuxdeploy` y `linuxdeploy-plugin-gtk`, compilando en Ubuntu 24.04** — *elegido.* Un solo fichero sin instalación, funciona en la mayoría de distribuciones y no tiene sandbox, así que localiza el CDM como ahora.
2. **Flatpak.** Es el estándar de GNOME, pero el sandbox impide leer el CDM de `/opt/google/chrome` sin permisos especiales, y Flathub no lo aceptaría.
3. **Tarball con `install.sh` (lo de ahora).** Solo funciona en Ubuntu con las mismas versiones de GTK que la máquina que compila, y depende de `dpkg`.

## Diseño

### Compilación
- Runner `ubuntu-24.04` (GTK 4.14, libadwaita 1.5, que es lo que pide `relm4` con `gnome_46`). Paquetes: `libgtk-4-dev libadwaita-1-dev libpipewire-0.3-dev libdbus-1-dev libclang-dev pkg-config`, más Rust estable.
- `cargo test --workspace` y luego `cargo build --release -p app`. Caché de cargo con `Swatinem/rust-cache`.
- Si con GTK 4.14 / libadwaita 1.5 no compila (alguna API más nueva), el builder cambia `ubuntu-24.04` por un contenedor de la Ubuntu más antigua que funcione, y anota el mínimo en README e `install.sh`.

### AppImage
- `linuxdeploy` + `linuxdeploy-plugin-gtk` (GTK 4) + `appimagetool` (vía `--output appimage`), descargados en el workflow desde sus releases continuas.
- Dentro van el binario, GTK4, libadwaita y sus dependencias, el `.desktop` y el icono. Fuera, como manda la lista de exclusiones de linuxdeploy: libc, GL/Vulkan/Mesa, libpipewire (se usa la del sistema para hablar con el demonio) y D-Bus.
- Nombre: `atemusic-x86_64.AppImage`.
- `--install`: copia el `.desktop` a `~/.local/share/applications/` con `Exec=` apuntando a la ruta real de la AppImage (`$APPIMAGE`) y el icono a `~/.local/share/icons/hicolor/scalable/apps/`. `--uninstall` los borra. Fuera de una AppImage (sin `$APPIMAGE`), `--install` explica que se use `packaging/install.sh`. Los textos pasan por i18n.

### Release
- Disparo: push a `main` (y `workflow_dispatch` para lanzarlo a mano).
- Tag `build-YYYYMMDD-<sha7>`; título `atemusic YYYY-MM-DD`; marcada como *latest*. Cuerpo breve: requisitos (Chrome para el CDM, PipeWire), `chmod +x`, `--install`, y aviso legal de una línea con enlace al README.
- La crea el propio workflow con `GITHUB_TOKEN` (`permissions: contents: write`), con `gh release create` o `softprops/action-gh-release`.
- El autor de la release y del tag es `github-actions[bot]`: no aparece nada personal.

### Dónde vive
El workflow está en `.github/workflows/appimage.yml`.

### Otros cambios
- `install.sh`: mínimos a GTK 4.14 y libadwaita 1.5 (lo que de verdad pide el código).
- `es.ftl`: `sidebar-home` = Inicio, `sidebar-library` = Biblioteca, `sidebar-new` = Nuevo, `sidebar-apple-music-playlists` = Playlists de Apple Music, y «Recently Added» = Añadido recientemente. Repasar `es.ftl` entero en busca de otros textos en inglés que se quedaron del original.
- README: captura en `docs/screenshot.png` (la del usuario, recortada sin la zona pixelada), sección «Descargar» con la AppImage y la sección actual pasa a «Compilar desde el código».

## Lo que decide el builder
- Versiones exactas de las actions y de linuxdeploy (fijadas por versión o hash cuando se pueda).
- Si el plugin GTK necesita ajustes (variables `DEPLOY_GTK_VERSION=4`, temas o iconos) para que la ventana se vea como en el sistema.

## Verificación
- Workflow en verde en GitHub y release con la AppImage.
- La AppImage descargada arranca en esta máquina (Ubuntu 26.10) y muestra la pantalla de login o la app con sesión, con el tema oscuro correcto.
- `--install` crea la entrada en el menú y `--uninstall` la quita.
- Comprobar que la release no muestra nada personal.
