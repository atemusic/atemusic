# AppImage con GitHub Actions — plan

> **Para agentes:** sub-skill obligatoria: `superpowers:executing-plans` (una tarea por sesión), con
> `superpowers:test-driven-development` donde haya código Rust. Pasos con casillas `- [ ]`.

**Objetivo:** que cada push a `main` en GitHub compile atemusic en Ubuntu 24.04, pase los tests y publique
una Release con `atemusic-x86_64.AppImage`; además, español sin términos en inglés y README con captura.

**Arquitectura:** un script `packaging/appimage.sh` (que se puede ejecutar en local o en CI) construye la
AppImage con linuxdeploy y su plugin GTK; un workflow `.github/workflows/appimage.yml` lo ejecuta y publica la
release con `GITHUB_TOKEN`. El binario gana `--install`/`--uninstall` para crear la entrada del menú.

**Tecnología:** GitHub Actions, linuxdeploy, linuxdeploy-plugin-gtk, appimagetool, Rust, Docker (solo para probar
en local la compilación en 24.04).

**Diseño:** `docs/plans/2026-12-07-appimage-ci-design.md` — **léelo entero antes de empezar**.

## Restricciones globales

- Rama `feat/appimage` en el worktree `../atemusic-appimage` (junto al repo). No fusionar, no hacer push y no
  borrar el worktree: eso lo hace el orquestador.
- Nada de secretos salvo `GITHUB_TOKEN` (`permissions: contents: write`). No incluir `libwidevinecdm.so`.
- Runner y base de compilación: `ubuntu-24.04` (GTK 4.14, libadwaita 1.5).
- Nombre del artefacto: `atemusic-x86_64.AppImage`. Tag `build-YYYYMMDD-<sha7>`, título
  `atemusic YYYY-MM-DD`, marcada como *latest*.
- Textos nuevos de la app por i18n en los seis `.ftl` (`es`, `en`, `fr`, `de`, `ru`, `pt`); el test de
  cobertura de `crates/i18n` exige los mismos ids en todos.
- Commits pequeños en español con el estilo del `git log` y la línea `Co-Authored-By` del modelo que los hace;
  `cargo test --workspace` y `cargo clippy --workspace --all-targets` sin fallos ni avisos nuevos. `cargo` en
  `~/.cargo/bin`. No tocar `target/` de otros worktrees.

## Foco de revisión

1. Ruta de la AppImage con espacios o acentos (`~/Descargas/Mis apps/atemusic-x86_64.AppImage`) → el `Exec=`
   del `.desktop` la cita bien y el lanzador funciona. Test en Tarea 2.
2. `--install` dos veces seguidas, o tras mover la AppImage → sobrescribe con la ruta nueva, sin duplicar. Test en
   Tarea 2.
3. `--install` fuera de una AppImage (sin `$APPIMAGE`) → mensaje que remite a `packaging/install.sh`, código de
   salida distinto de 0, sin crear nada. Test en Tarea 2.
4. AppImage en un sistema con tema oscuro → se ve con el estilo de libadwaita, no con el de GTK por defecto ni sin
   iconos. Se comprueba a ojo en Tarea 3.
5. Dos pushes el mismo día → dos releases distintas (el sha del tag las separa) y la última queda como *latest*.
   Se comprueba en la revisión del workflow (Tarea 3).

---

### Tarea 1 — español sin inglés, `install.sh` y README

**Ficheros:** `crates/i18n/locales/es/atemusic.ftl`, `packaging/install.sh`, `packaging/test-install.sh` (si
comprueba versiones), `README.md`, crear `docs/screenshot.png`.

- [ ] **Paso 1:** en `es.ftl`, cambiar: `sidebar-home` → `Inicio`; `sidebar-library` → `Biblioteca`;
  `sidebar-new` → `Nuevo`; `sidebar-apple-music-playlists` → `Playlists de Apple Music`; `recent-added` →
  `Añadido recientemente`; `home-recently-played` → `Escuchado recientemente`; `search-top-results` →
  `Mejores resultados`. Repasar el resto de `es.ftl` por si queda algún texto en inglés que no sea nombre propio
  o término aceptado en español («Playlist», «Podcast», «Token», «Apple Music»), y si aparecen tests que
  comparen con los textos viejos, actualizarlos.
- [ ] **Paso 2:** `install.sh`: `MIN_GTK="4.14"` y `MIN_ADW="1.5"`, y que el mensaje de versión insuficiente no
  hable de «el equipo de origen». `bash packaging/test-install.sh` en verde.
- [ ] **Paso 3:** captura: recortar `/tmp/atemusic-screenshot-raw.png` (1695×1019) quitando la barra lateral
  pixelada, es decir, las columnas `x < 270`, y guardarla como `docs/screenshot.png` (PNG optimizado; vale
  Python con PIL: `python3 -I`). Mirar el resultado y comprobar que no se ve nada pixelado.
- [ ] **Paso 4:** README:
  - Captura bajo el título: `![atemusic](docs/screenshot.png)`.
  - Nueva sección **«Descargar»** antes de «Compilar»: enlace a
    `https://github.com/atemusic/atemusic/releases/latest`, `chmod +x atemusic-x86_64.AppImage`,
    `./atemusic-x86_64.AppImage`, y `./atemusic-x86_64.AppImage --install` para añadirla al menú
    (`--uninstall` para quitarla). Requisitos: x86_64, distribución de 2024 o posterior (Ubuntu 24.04, Debian 13,
    Fedora 40…), PipeWire, Google Chrome para el CDM y, en algunas distribuciones, `libfuse2`.
  - La sección actual «Compilar e instalar» pasa a **«Compilar desde el código»**, con GTK ≥ 4.14 y
    libadwaita ≥ 1.5.
- [ ] **Paso 5:** `cargo test -p i18n -p app` en verde. Commits `fix(i18n): términos en español en la barra
  lateral, recientes y búsqueda` y `docs: captura, descarga como AppImage y requisitos reales`.

### Tarea 2 — `--install` y `--uninstall`

**Ficheros:** crear `crates/app/src/desktop_install.rs` y `crates/app/tests/desktop_install.rs`; modificar
`crates/app/src/lib.rs`, `crates/app/src/main.rs` y los seis `.ftl`.

**Produce:**
```rust
// app::desktop_install
/// Contenido del .desktop con Exec= apuntando a `appimage` (citado según la especificación de entradas de escritorio:
/// entre comillas dobles y con `"`, `` ` ``, `$` y `\` escapados) e Icon=io.github.atemusic.Atemusic.
pub fn desktop_entry(template: &str, appimage: &Path) -> String;
/// Escribe el .desktop en `home/.local/share/applications/io.github.atemusic.Atemusic.desktop` y el icono en
/// `home/.local/share/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg`; sobrescribe si ya existen.
pub fn install(home: &Path, appimage: &Path) -> std::io::Result<()>;
/// Borra ambos ficheros; que no existan no es error.
pub fn uninstall(home: &Path) -> std::io::Result<()>;
```
El `.desktop` y el SVG de `data/` van incrustados en el binario con `include_str!`. `desktop_entry` sustituye la
línea `Exec=` de la plantilla (conservando el resto, traducciones incluidas) por `Exec=<ruta citada> %U`, o sin
`%U` si la plantilla no lo tiene, y añade `TryExec=` con la ruta sin citar.

- [ ] **Paso 1: tests que fallan** en `crates/app/tests/desktop_install.rs`:
  - `desktop_entry` con `/home/u/Descargas/Mis apps/atemusic-x86_64.AppImage` → la línea `Exec=` es
    `Exec="/home/u/Descargas/Mis apps/atemusic-x86_64.AppImage"` (más `%U` si procede); una ruta con `$` y `"`
    sale escapada; las líneas `Name=`, `Comment[fr]=` e `Icon=` de la plantilla siguen ahí.
  - `install` en un `HOME` temporal crea los dos ficheros; llamarlo otra vez con otra ruta deja un solo `.desktop`
    con la ruta nueva.
  - `uninstall` los borra; llamarlo sin que existan devuelve `Ok`.
- [ ] **Paso 2:** `cargo test -p app --test desktop_install` → falla.
- [ ] **Paso 3:** implementar. En `main.rs`, antes de arrancar GTK y después de `i18n::init`:
  - `--install`: si existe la variable `APPIMAGE`, `install(home, APPIMAGE)`, imprimir `tr("install-done")` y
    salir con 0. Sin `APPIMAGE`, imprimir `tr("install-not-appimage")` (que remite a
    `packaging/install.sh`) y salir con 2. Si falla la E/S, `tr("install-failed")` con el detalle y salir con 1.
    Al terminar, ejecutar `update-desktop-database ~/.local/share/applications` si existe, ignorando sus errores.
  - `--uninstall`: `uninstall(home)`, imprimir `tr("uninstall-done")` y salir con 0.
  - Ids `install-done`, `install-not-appimage`, `install-failed` (con `{ $detail }`) y `uninstall-done`, en los
    seis idiomas.
- [ ] **Paso 4:** `cargo test --workspace` y clippy en verde.
- [ ] **Paso 5:** commit `feat(app): --install y --uninstall para la AppImage`.

### Tarea 3 — AppImage y workflow

**Ficheros:** crear `packaging/appimage.sh` y `.github/workflows/appimage.yml`; `.gitignore` (añadir
`/AppDir` y `*.AppImage`).

- [ ] **Paso 1: `packaging/appimage.sh`** (bash, `set -euo pipefail`): sin argumentos compila
  `cargo build --release -p app` (`--no-build` usa el binario ya compilado), descarga en una caché
  (`${XDG_CACHE_HOME:-~/.cache}/atemusic-appimage/`) `linuxdeploy-x86_64.AppImage`,
  `linuxdeploy-plugin-gtk.sh` y `linuxdeploy-plugin-appimage-x86_64.AppImage` de sus releases continuas, y
  ejecuta linuxdeploy con `--appdir AppDir --executable target/release/atemusic --desktop-file data/… --icon-file
  data/icons/…/io.github.atemusic.Atemusic.svg --plugin gtk --output appimage`, con `DEPLOY_GTK_VERSION=4`,
  `LDAI_OUTPUT=atemusic-x86_64.AppImage` (o la variable equivalente de la versión que uses) y
  `APPIMAGE_EXTRACT_AND_RUN=1`, para que funcione sin FUSE en contenedores y CI. Que **no** meta libpipewire
  en la AppImage (`--exclude-library 'libpipewire-0.3.so*'`) y que el plugin GTK no fuerce un tema claro: si el
  hook de arranque que genera fija `GTK_THEME`, quitarlo, porque libadwaita gestiona el tema. Salida:
  `atemusic-x86_64.AppImage` en la raíz del repo.
- [ ] **Paso 2: prueba en 24.04 con Docker** (lo que hará CI):
  `docker run --rm -v "$PWD":/src -w /src ubuntu:24.04 bash -c '<instalar dependencias, rustup estable,
  packaging/appimage.sh>'`, con un `CARGO_TARGET_DIR` dentro del contenedor (por ejemplo `/tmp/target`) para no
  ensuciar `target/` con binarios de otra glibc. Si no compila con GTK 4.14 o libadwaita 1.5, para y explica en
  el informe qué API falla: lo decide el orquestador.
- [ ] **Paso 3: probar la AppImage en esta máquina** (Ubuntu 26.10). Ejecutarla en Broadway (`gtk4-broadwayd :9`,
  `GDK_BACKEND=broadway BROADWAY_DISPLAY=:9`) con un `HOME` temporal y `--no-keyring`, capturar
  http://localhost:8089 con Chrome headless (`--screenshot`) y comprobar que se ve la pantalla de login con el
  estilo de libadwaita (botón naranja o azul redondeado, no el estilo de GTK por defecto). Probar también
  `--install` y `--uninstall` con ese `HOME` temporal. Guardar los PID y cerrar con `kill <pid>`, nunca con
  `pkill`.
- [ ] **Paso 4: workflow `.github/workflows/appimage.yml`:**
  - `on: push: branches: [main]` y `workflow_dispatch`. `permissions: contents: write`.
    `concurrency: appimage-${{ github.ref }}` sin cancelar la que esté en curso.
  - Job en `ubuntu-24.04`: `actions/checkout`, `dtolnay/rust-toolchain@stable`, `Swatinem/rust-cache`,
    `apt-get install` de `libgtk-4-dev libadwaita-1-dev libpipewire-0.3-dev libdbus-1-dev libclang-dev
    pkg-config libfuse2t64 desktop-file-utils` (más lo que hayas necesitado en el Paso 2), `cargo test --workspace`
    y `packaging/appimage.sh`.
  - Release: tag `build-$(date -u +%Y%m%d)-${GITHUB_SHA::7}`, título `atemusic $(date -u +%Y-%m-%d)`,
    `--latest`, con el AppImage como fichero adjunto; con `gh release create` y `GH_TOKEN: ${{ github.token }}`.
    Cuerpo (en inglés y en español, breve): requisitos (x86_64, distribución de 2024 o posterior, PipeWire,
    Google Chrome para el CDM Widevine), `chmod +x`, `--install`, y «Unofficial; not affiliated with Apple. See
    the README.» con enlace.
  - Fijar las actions por versión mayor (`@v4`…) y no usar ninguna sin mantenimiento.
  - Validar la sintaxis con `actionlint` si está disponible (o en Docker: `rhysd/actionlint`).
- [ ] **Paso 5:** commits `feat(packaging): AppImage con linuxdeploy` y `ci: AppImage y release en cada push a
  main`. Informe con: tamaño de la AppImage, qué bibliotecas incluye (`--appimage-extract` y `ls
  squashfs-root/usr/lib`), captura descrita del Paso 3 y salida de actionlint.
