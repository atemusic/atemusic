# Aviso y actualización de versión — plan de implementación

> **Para agentes:** cada tarea se ejecuta en una sesión nueva (Sonnet, effort medium). Usar superpowers:test-driven-development y superpowers:verification-before-completion. Los pasos usan casillas `- [ ]`.

**Objetivo:** que atemusic detecte una release nueva en GitHub, avise con un punto rojo y permita actualizar el AppImage desde la app.

**Arquitectura:** módulo `update` (lógica pura + red, sin GTK) en el crate `app`; `build_info` expone el tag/día incrustados al compilar; `views/update.rs` cablea el comprobador periódico con el pie de la barra lateral.

**Stack:** Rust, reqwest 0.12 (rustls) ya presente, tokio, relm4/libadwaita, wiremock y tempfile (dev-deps ya presentes), Fluent (`crates/i18n`).

**Spec:** `docs/plans/2026-12-07-self-update-design.md`

## Global Constraints

- Repo: rama `feat/self-update` en un worktree; al terminar se fusiona a master (no preguntar) y se borran artefactos `target/` del worktree.
- Comentarios y mensajes de commit en español; identificadores en inglés (como el resto del repo).
- Textos nuevos en los 6 `.ftl` (es/en/fr/de/ru/pt) con las mismas claves; existe un test de paridad en `crates/i18n` que debe seguir en verde.
- Tag de release: `build-AAAAMMDD-sha7`; asset: `atemusic-x86_64.AppImage`; endpoint: `https://api.github.com/repos/atemusic/atemusic/releases/latest`.
- Petición HTTP anónima con `User-Agent: atemusic` (genérico, sin datos del usuario).
- Antes de cada commit: `cargo test --workspace` y `cargo clippy -p app` sin avisos nuevos.

## Review Focus

- Release sin el asset AppImage → hay aviso pero solo con enlace, nunca «instalar» (Task 2).
- Asset sin `digest` sha256 → no se instala sin verificar; solo enlace (Task 2).
- Descarga con sha256 distinto o truncada → se borra el temporal y el AppImage actual queda intacto (Task 3).
- Directorio de `$APPIMAGE` no escribible o ruta con espacios/comillas → cae al enlace sin romper nada (Task 3 y 5).
- Sin red / 403 por límite de la API / JSON inesperado → silencio, sin pánico, reintento en el siguiente ciclo (Task 2 y 5).
- Build de fuente sin día de commit (sin git) → nunca avisa (Task 2).

---

### Task 1: Identidad de la build

**Files:**
- Create: `crates/app/build.rs`, `crates/app/src/build_info.rs`
- Modify: `crates/app/src/lib.rs` (añadir `pub mod build_info;`), `.github/workflows/appimage.yml`

**Interfaces:**
- Produces:
  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub struct BuildInfo { pub tag: Option<&'static str>, pub commit_day: Option<&'static str> }
  pub fn current() -> BuildInfo;                 // lee option_env!("ATEMUSIC_BUILD_TAG") y option_env!("ATEMUSIC_COMMIT_DAY")
  pub fn tag_day(tag: &str) -> Option<&str>;     // "build-20261207-ab12cd3" -> Some("20261207"); formato inválido -> None
  pub fn display_version(b: &BuildInfo) -> String; // tag si lo hay; si no env!("CARGO_PKG_VERSION")
  ```

- [ ] **Step 1: Tests en `build_info.rs`:** `tag_day_extracts_day` (`"build-20261207-ab12cd3"` → `Some("20261207")`), `tag_day_rejects_garbage` (`""`, `"v1.2"`, `"build-2026-ab"`, `"build-20261207"` → `None`), `display_version_prefers_tag` y `display_version_falls_back_to_cargo_version`.
- [ ] **Step 2:** Ejecutar `cargo test -p app build_info` — debe fallar (no compila).
- [ ] **Step 3:** Implementar `build_info.rs` según las firmas. `tag_day` exige `build-` + 8 dígitos + `-` + resto no vacío.
- [ ] **Step 4:** `build.rs`: ejecutar `git log -1 --format=%cd --date=format-local:%Y%m%d` con `TZ=UTC` en el directorio del workspace; si sale bien y son 8 dígitos, `cargo:rustc-env=ATEMUSIC_COMMIT_DAY=<día>`; si falla (sin git), no emitir nada. Añadir `cargo:rerun-if-env-changed=ATEMUSIC_BUILD_TAG` y `cargo:rerun-if-changed=../../.git/HEAD`. `ATEMUSIC_BUILD_TAG` lo pasa el entorno, no `build.rs`.
- [ ] **Step 5:** `appimage.yml`: nuevo paso antes de `Test`/`Build AppImage` que calcule `TAG="build-$(git log -1 --format=%cd --date=format-local:%Y%m%d)-${GITHUB_SHA::7}"` con `TZ=UTC` y lo exporte a `$GITHUB_ENV` como `ATEMUSIC_BUILD_TAG`; el paso `Publish release` usa `$ATEMUSIC_BUILD_TAG` en vez de calcular el tag con `date`. El `TITLE` sigue usando el día del tag.
- [ ] **Step 6:** Verificar: `cargo test -p app build_info` pasa; `ATEMUSIC_BUILD_TAG=build-20261207-abcdef0 cargo build -p app` compila; `python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/appimage.yml'))"` no da error.
- [ ] **Step 7:** Commit `feat(app): identidad de la build (tag y día del commit incrustados)`.

---

### Task 2: Módulo `update` — consulta de la última release

**Files:**
- Create: `crates/app/src/update.rs`
- Modify: `crates/app/src/lib.rs` (`pub mod update;`)
- Test: tests dentro de `update.rs` con `wiremock`

**Interfaces:**
- Consumes: `build_info::{BuildInfo, tag_day}` (Task 1).
- Produces:
  ```rust
  pub const LATEST_URL: &str = "https://api.github.com/repos/atemusic/atemusic/releases/latest";
  pub const ASSET_NAME: &str = "atemusic-x86_64.AppImage";
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct Asset { pub url: String, pub sha256: Option<String> }   // sha256 en minúsculas, sin el prefijo "sha256:"
  #[derive(Clone, Debug, PartialEq, Eq)]
  pub struct Release { pub tag: String, pub page_url: String, pub asset: Option<Asset> }
  #[derive(Debug, thiserror::Error)]
  pub enum UpdateError { #[error("network: {0}")] Network(String), #[error("unexpected response: {0}")] Parse(String), #[error("io: {0}")] Io(String), #[error("checksum mismatch")] Checksum }
  pub async fn fetch_latest(client: &reqwest::Client, url: &str) -> Result<Release, UpdateError>;
  pub fn is_newer(current: &BuildInfo, latest_tag: &str) -> bool;
  pub fn http_client() -> Result<reqwest::Client, UpdateError>;   // User-Agent "atemusic", timeout 15 s
  ```

- [ ] **Step 1: Tests de `is_newer`:** con tag propio: distinto → `true`, igual → `false`. Sin tag y `commit_day = Some("20261201")`: `latest_tag = "build-20261207-x1"` → `true`; mismo día `"build-20261201-x1"` → `false`; más antiguo → `false`. Sin tag y sin `commit_day` → `false`. `latest_tag` con formato inválido → `false`.
- [ ] **Step 2: Tests de `fetch_latest` con wiremock** (servidor local, `url = server.uri() + "/latest"`): JSON de GitHub (`tag_name`, `html_url`, `assets[{name, browser_download_url, digest: "sha256:<hex>"}]`) → `Release` con asset y sha256; JSON sin el asset `ASSET_NAME` → `asset: None`; asset sin `digest` → `Asset.sha256 == None`; HTTP 403 → `Err(Network)`; cuerpo `not json` → `Err(Parse)`.
- [ ] **Step 3:** Ejecutar los tests: fallan.
- [ ] **Step 4:** Implementar. Deserializar con structs privados `serde`; si `serde`/`serde_json` no están aún en `crates/app/Cargo.toml`, añadirlos (ya están en el workspace por otros crates) y `sha2`+`hex` solo si hacen falta en Task 3 (no aquí).
- [ ] **Step 5:** `cargo test -p app update` pasa. Commit `feat(app): consulta de la última release de GitHub`.

---

### Task 3: Módulo `update` — descarga, verificación y reemplazo

**Files:**
- Modify: `crates/app/src/update.rs`, `crates/app/Cargo.toml` (añadir `sha2`, `hex` si no están)
- Test: tests en `update.rs` con `wiremock` + `tempfile`

**Interfaces:**
- Consumes: `Asset`, `UpdateError` (Task 2).
- Produces:
  ```rust
  /// Descarga `asset` a un temporal en el mismo directorio que `appimage`, verifica sha256 (exigido: sin sha256 → Err(Parse)),
  /// pone modo 0o755 y lo renombra sobre `appimage` (atómico). Ante cualquier error borra el temporal y deja `appimage` intacto.
  pub async fn download_and_replace(client: &reqwest::Client, asset: &Asset, appimage: &Path) -> Result<(), UpdateError>;
  /// true si se puede crear un fichero en el directorio de `appimage`.
  pub fn can_replace(appimage: &Path) -> bool;
  /// Sustituye el proceso por `appimage` con los mismos argumentos que el actual (std::os::unix::process::CommandExt::exec); solo vuelve si falla.
  pub fn relaunch(appimage: &Path) -> std::io::Error;
  ```

- [ ] **Step 1: Tests:** (a) `replaces_on_matching_digest`: wiremock sirve bytes `b"new"`; asset con su sha256; fichero `old` en tempdir → tras la llamada el contenido es `b"new"`, es ejecutable (modo `& 0o111 != 0`) y no queda ningún temporal en el directorio. (b) `keeps_original_on_digest_mismatch`: sha distinto → `Err(Checksum)`, el original conserva `b"old"`, sin temporales. (c) `refuses_without_digest`: `sha256: None` → `Err(Parse)` y no se hace ninguna petición de descarga (mock con `expect(0)`). (d) `keeps_original_on_http_error`: 500 → `Err(Network)`, original intacto. (e) `can_replace_false_on_readonly_dir`: directorio con permisos `0o555` → `false`; ruta con espacios y comillas en el nombre funciona en el caso (a).
- [ ] **Step 2:** Ejecutar: fallan.
- [ ] **Step 3:** Implementar `download_and_replace` (descarga en streaming a `tempfile::NamedTempFile::new_in(dir)`, hash incremental, `persist(appimage)` al final), `can_replace` y `relaunch` (`Command::new(appimage).args(std::env::args_os().skip(1)).exec()`; no se testea `relaunch`).
- [ ] **Step 4:** `cargo test -p app update` pasa. Commit `feat(app): descarga verificada y reemplazo atómico del AppImage`.

---

### Task 4: Pie de la barra lateral — punto rojo y entrada «Actualizar»

**Files:**
- Modify: `crates/app/src/views/sidebar.rs` (struct `UserFooter`, `Sidebar`), `crates/i18n/locales/{es,en,fr,de,ru,pt}/atemusic.ftl`
- Test: tests de `sidebar.rs` y de paridad de `crates/i18n`

**Interfaces:**
- Produces (en `Sidebar`):
  ```rust
  pub fn set_update_available(&self, version: Option<&str>);   // Some → punto rojo + entrada «Actualizar a la versión X»; None → oculta ambos
  pub fn connect_update(&self, f: impl Fn() + 'static);        // callback de la entrada
  pub fn update_label(version: &str) -> String;                // texto de la entrada con la clave `sidebar-update`
  ```
- Claves `.ftl` nuevas: `sidebar-update = Update to version { $version }` (y traducciones), usadas por Task 5: `update-downloading`, `update-failed`, `update-new-version-link` (texto del aviso cuando solo hay enlace; en Task 5 se define su uso, aquí solo se declaran las 4 claves en los 6 idiomas).

- [ ] **Step 1: Test** `update_label_contains_version` (`update_label("build-20261207-ab12cd3")` contiene el tag) y el test de paridad existente de i18n debe fallar mientras falten claves.
- [ ] **Step 2:** Ejecutar `cargo test -p app sidebar` y `cargo test -p i18n`: fallan.
- [ ] **Step 3:** Añadir las claves a los 6 `.ftl` (en/es redactados; fr/de/ru/pt traducidos con cuidado).
- [ ] **Step 4:** Implementar en `UserFooter`: avatar dentro de un `gtk::Overlay` con un `gtk::Box` de 10×10 clase CSS `update-dot` (esquina superior derecha, `halign=End, valign=Start`, oculto por defecto); botón extra `update` al principio del menú, oculto por defecto; CSS registrado una vez con `gtk::CssProvider` en `Sidebar::new` (fondo `@error_color`, `border-radius: 5px`). `connect_update` sigue el patrón de `on_about`.
- [ ] **Step 5:** `cargo test --workspace` pasa. Revisión visual con Broadway según la memoria `test-via-installed-dist`: el punto se ve con `set_update_available(Some("x"))` forzado temporalmente (no dejar el forzado en el commit).
- [ ] **Step 6:** Commit `feat(ui): punto rojo y entrada «Actualizar» en el menú del usuario`.

---

### Task 5: Comprobador periódico y flujo de actualización

**Files:**
- Create: `crates/app/src/views/update.rs`
- Modify: `crates/app/src/views/mod.rs` (`mod update;` y `update::register(ctx);` en `register_all` tras `profile::register`), `crates/app/src/views/profile.rs` («Acerca de» con `build_info::display_version`)

**Interfaces:**
- Consumes: `Sidebar::{set_update_available, connect_update}` (Task 4), `update::{http_client, fetch_latest, is_newer, can_replace, download_and_replace, relaunch, LATEST_URL}` (Tasks 2–3), `build_info::current()`, `bridge::forward_async`, `ctx.services.rt`, `ctx.shell.{sidebar,window}`.
- Produces: `pub fn register(ctx: &Ctx)` en `views/update.rs`.

- [ ] **Step 1: Lógica pura testable** en `views/update.rs`: `enum Action { InstallFromAppImage(PathBuf), OpenLink }` y `fn choose_action(release: &Release, appimage_env: Option<&OsStr>, can_replace: impl Fn(&Path) -> bool) -> Action`. Tests: con `$APPIMAGE` definido, asset con sha256 y directorio escribible → `InstallFromAppImage`; sin `$APPIMAGE` → `OpenLink`; asset `None` → `OpenLink`; asset sin sha256 → `OpenLink`; directorio no escribible → `OpenLink`. Primero los tests, ver fallar, implementar.
- [ ] **Step 2: Comprobador:** en `register`, tarea tokio en `ctx.services.rt`: `fetch_latest` al arrancar y cada 6 h (`tokio::time::interval`, primer tick inmediato); si `is_newer` → enviar `Some(Release)` por `async_channel` a un `forward_async` que llama `sidebar.set_update_available(Some(&release.tag))` y guarda la release en un `Rc<RefCell<Option<Release>>>`; si ya no es nueva, `None`. Errores: ignorados.
- [ ] **Step 3: Pulsar «Actualizar»:** `sidebar.connect_update`: según `choose_action`: `OpenLink` → `gtk::UriLauncher::new(&release.page_url).launch(Some(&window), gio::Cancellable::NONE, |_| {})`; `InstallFromAppImage(path)` → `adw::AlertDialog` con `update-downloading` mientras corre `download_and_replace` en el runtime tokio; si `Ok` → `relaunch(&path)` (si devuelve error, mostrar `update-failed`); si `Err` → cerrar el diálogo, mostrar `update-failed` con el motivo traducido vía `user_error` y abrir el enlace como alternativa.
- [ ] **Step 4: «Acerca de»** en `profile.rs`: `.version(&build_info::display_version(&build_info::current()))`.
- [ ] **Step 5:** `cargo test --workspace` y `cargo clippy -p app` limpios.
- [ ] **Step 6: Prueba de extremo a extremo manual** (anotada en `docs/plans/2026-12-07-self-update-manual-checklist.md`, crearlo en esta tarea): (1) compilar con `ATEMUSIC_BUILD_TAG=build-20200101-0000000`, apuntar `LATEST_URL` a un servidor local con un JSON de release y un AppImage de prueba (script con `python3 -m http.server`), ver punto rojo y entrada; (2) actualizar → el fichero se reemplaza y la app relanza; (3) sin red → sin punto, sin errores; (4) build de fuente (sin tag) con día antiguo → aviso con enlace.
- [ ] **Step 7:** Commit `feat(ui): comprobación periódica de versión y actualización del AppImage`.

---

## Autorrevisión

- **Cobertura del diseño:** identidad de la build (T1), módulo update/decisión/API/digest (T2), descarga y reemplazo atómico/fallback (T3), punto rojo, menú, 6 idiomas (T4), comprobación cada 6 h, «Acerca de» con versión, diálogo y relanzado, enlace para fuente (T5), CI (T1). Sin huecos.
- **Consistencia de tipos:** `BuildInfo`, `Release`, `Asset`, `UpdateError` y las firmas de `update` coinciden entre T1–T5.
