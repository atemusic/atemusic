# atemusic Fase 3b (interfaz GTK4 + libadwaita) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** La aplicación de escritorio `atemusic`, que sustituye a Cider: buscar, explorar el catálogo, ver la biblioteca, reproducir con cola, añadir a la biblioteca y crear y editar playlists, con una interfaz nativa de GNOME e integración MPRIS.

**Architecture:**
- Crate binario `crates/app` con GTK4 + libadwaita + Relm4. El hilo principal es GTK; un runtime tokio de 2 hilos va aparte.
- Los eventos del motor y las respuestas de `library` llegan a la interfaz por un puente `async-channel` → `glib::MainContext::spawn_local`.
- La lógica de cada vista vive en *view-models* puros (structs sin GTK) con tests unitarios. Los widgets solo pintan el estado del view-model y envían intenciones.

**Tech Stack:** gtk4-rs, libadwaita-rs, relm4 y relm4-components (versiones estables compatibles entre sí y con el GTK del sistema), async-channel, más los crates existentes: `player`, `apple-source`, `am-auth`, `am-api`, `library`, `cache` y `mpris`.

**Spec:** `docs/plans/2026-11-21-atemusic-design.md` §5.7, §2 y §8. API del motor: `player::engine`. API de datos: `library::Library` (`Query`/`Update`, SWR) y `am_auth::{LoginFlow, KeyringStore, resolve_user_session}`.

**Bloqueo:** requiere `sudo apt install libgtk-4-dev libadwaita-1-dev`, que debe ejecutar el usuario. Sin eso no compila.

**Nota del orquestador:** el usuario está ausente. El diseño visual concreto se deja al implementador (§5.7: «dentro de las guías de GNOME/libadwaita»). Las decisiones de este plan son del orquestador.

## Global Constraints

- Las de las fases anteriores siguen vigentes; `cargo` está en `~/.cargo/bin`.
- App ID: `io.github.atemusic.Atemusic`. Ejecutable: `atemusic`. `DesktopEntry` de MPRIS: `atemusic` (coherente con `crates/mpris`).
- Nunca se bloquea el hilo de GTK: toda red, CDM y SQLite va en tokio o en hilos aparte.
- Las listas largas usan `gtk::ListView`/`GridView` con `gio::ListStore` y una factoría (virtualizadas). Nada de `ListBox` con cientos de filas.
- Carátulas:
  - se cargan de forma asíncrona con `library.artwork_file(art, px)` y `gdk::Texture::from_filename` fuera del hilo principal;
  - el tamaño se pide según el widget: 64 px en filas, 256 px en tarjetas y 512 px en el detalle;
  - hay una caché en memoria LRU de texturas de **≤ 64** entradas.
- Presupuesto de RAM (diseño §2): proceso completo **≤ 110 MiB** reproduciendo; nuestro código **≤ 30 MiB** sin CDM. Si la interfaz lo supera, se documenta el desglose en los hallazgos.
- Textos de la interfaz en español. Todas las cadenas visibles pasan por una función `tr()` trivial, para poder traducirlas en el futuro.
- Errores: un `adw::Toast` para los recuperables; si `EngineError.kind == Auth` o la API devuelve `UserTokenInvalid`, un diálogo «Vuelve a iniciar sesión» que lanza el login.

## Review Focus

1. Arranque sin sesión → diálogo de primer inicio (login por navegador o pegado), y nunca un pánico ni una ventana vacía sin explicación. Test del view-model `onboarding_without_session_shows_login`.
2. Arranque sin CDM instalado → la app abre y permite navegar, pero «Reproducir» muestra un mensaje claro con las rutas buscadas (`LocateError`). Test del view-model `play_without_cdm_reports_paths`.
3. Sin red al arrancar → se pinta la caché y un toast «Sin conexión», y se reintenta al pulsar «Actualizar». Test del view-model `stale_shown_when_refresh_fails`.
4. Búsqueda mientras se escribe → debounce de **300 ms**; los resultados de consultas antiguas se descartan (por id de consulta). Test `search_debounce_and_drop_stale`.
5. Cerrar la ventana mientras suena → apagado ordenado (`shutdown_and_join`, `release` de sesiones, MPRIS fuera del bus) en **< 2 s**. Test de integración del módulo de apagado con fakes.

## Ejecución

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. Esqueleto de la app, arranque, puente de eventos y primer inicio | GTK instalado | Sonnet |
| 2. Barra de reproducción, panel de cola y MPRIS | 1 | Sonnet |
| 3. Vista de búsqueda | 1 | Sonnet |
| 4. Biblioteca, vistas de detalle y acciones de playlist/biblioteca | 1 | Sonnet |
| 5. `.desktop`, icono, empaquetado, medición y checklist | 2, 3, 4 | Haiku |

Las tareas 2, 3 y 4 pueden ir en paralelo tras la 1, cada una en su módulo de `crates/app/src/views/` y `crates/app/src/vm/`. La ventana principal (Tarea 1) expone un punto de registro de páginas, para que no editen el mismo fichero.

---

### Task 1: esqueleto, arranque y primer inicio

**Files:** Create `crates/app/{Cargo.toml,src/main.rs,src/app.rs,src/runtime.rs,src/bridge.rs,src/shutdown.rs,src/vm/onboarding.rs,src/views/onboarding.rs,src/views/mod.rs,src/vm/mod.rs,src/tr.rs}`; Test `crates/app/tests/{onboarding.rs,shutdown.rs}`.

**Interfaces:**
- Produces:
  - `runtime::Services { rt: tokio::runtime::Runtime, api: Arc<AppleMusicClient>, library: Arc<Library>, engine: Option<EngineHandle>, cdm_error: Option<String> }`, construido por `Services::bootstrap(session: UserSession) -> Result<Services, BootstrapError>`. Carga el CDM con `locate_cdm`; si falla, `engine = None` y `cdm_error = Some(Display de LocateError)`.
  - `bridge::spawn_forward<T: Send + 'static>(rx, f: impl Fn(T) + 'static)`: lleva mensajes de canales de hilos o tokio al hilo GTK.
  - `vm::onboarding::Onboarding`, una máquina de estados pura: `NeedsLogin | LoggingIn | Ready(UserSession) | Failed(String)` con `fn start(resolved: Option<UserSession>) -> Self`, `fn on_token(&mut self, t: String)` y `fn on_error(&mut self, e: String)`.
  - La ventana es un `adw::ApplicationWindow` con `adw::NavigationSplitView`. Barra lateral: Buscar, Biblioteca (Playlists, Álbumes, Canciones) y Mis playlists. Hay un registro `views::Pages` donde las tareas 3 y 4 añaden su página, y una zona inferior reservada para la barra de reproducción (Tarea 2).
  - `shutdown::shutdown(services, mpris: Option<MprisServer>, timeout: Duration) -> ShutdownReport`.
- [ ] **Step 1: Tests que fallan** (view-model y apagado, sin display):
  - `onboarding_without_session_shows_login`
  - `onboarding_token_moves_to_ready`
  - `play_without_cdm_reports_paths`: `Services` con un locate fake que falla → `cdm_error` contiene las rutas.
  - `shutdown_completes_under_2s`: con un `Engine` sobre los fakes de `player::test_support`.
- [ ] **Step 2:** `cargo test -p app` → FAIL.
- [ ] **Step 3: Implementar.** El primer inicio ofrece «Iniciar sesión con el navegador» (`LoginFlow` + `open_in_browser`, con la URL visible y copiable) y «Pegar token» (`adw::PasswordEntryRow` + `parse_pasted_token`), y guarda en `KeyringStore`.
- [ ] **Step 4:** `cargo test -p app` → PASS; `cargo build --release -p app` OK. Si `xvfb-run` está disponible, `xvfb-run -a timeout 5 ./target/release/atemusic --no-keyring` arranca y se cierra sin pánico (salida 124 por el timeout, o 0); si no, se anota.
- [ ] **Step 5: Commit** con `feat(app): application skeleton, bootstrap, event bridge and onboarding`.

### Task 2: barra de reproducción, cola y MPRIS

**Files:** Create `crates/app/src/vm/player.rs`, `crates/app/src/views/player_bar.rs` y `crates/app/src/views/queue.rs`; Test `crates/app/tests/player_vm.rs`.

**Interfaces:**
- Consumes: `EngineHandle`, `Event`, `EngineSnapshot`, `Library::track_meta(_cached)`, `MprisServer` (con la feature `library` de `mpris`).
- Produces:
  - `vm::player::PlayerVm` con `fn apply(&mut self, ev: &Event)` y estos campos: título, artista, carátula, posición, duración, estado, volumen y cola con metadatos.
  - Intenciones: `fn intent_toggle()`, `next()`, `prev()`, `seek(f64 /*0..1*/)`, `volume(f32)`, `play_queue(ids, start)`, `enqueue(ids)`, `play_next(id)`, `remove(i)` y `move_item(from, to)`. Cada una devuelve el `Command` que hay que enviar.
  - La barra inferior muestra carátula, título y artista, anterior, play/pausa, siguiente, el progreso (arrastrable, que solo envía `Seek` al soltar), el volumen y el botón de cola.
  - La cola va en un panel lateral (`adw::OverlaySplitView`) con reordenación por arrastre.
  - `MprisServer` se arranca al crear `Services`, y todos los `Event` se le reenvían.
- [ ] **Step 1: Tests que fallan:**
  - `position_events_update_progress`
  - `seeked_resets_progress`
  - `error_auth_requests_relogin`
  - `seek_fraction_to_duration`
  - `queue_edit_intents_map_to_commands`
- [ ] **Step 2–4:** FAIL → implementar → `cargo test -p app` PASS.
- [ ] **Step 5: Commit** con `feat(app): player bar, queue panel and MPRIS`.

### Task 3: búsqueda

**Files:** Create `crates/app/src/vm/search.rs` y `crates/app/src/views/search.rs`; Test `crates/app/tests/search_vm.rs`.

**Interfaces:**
- `vm::search::SearchVm`:
  - `fn on_input(&mut self, text: &str, now: Instant) -> Option<QueryId>`: devuelve una consulta solo tras 300 ms sin cambios; lo consulta un temporizador de glib.
  - `fn on_results(&mut self, q: QueryId, r: SearchResults)`: descarta lo que no sea la última consulta.
  - `fn on_failed(&mut self, q, msg)`.
- La vista muestra secciones Canciones, Álbumes, Artistas y Playlists.
  - Clic en una canción → reproduce la canción y, a continuación, el resto de resultados de canciones.
  - Clic en álbum, artista o playlist → abre su detalle (página de la Tarea 4, por el registro `Pages`).
  - Menú contextual de canción: «Reproducir a continuación», «Añadir a la cola», «Añadir a la biblioteca» y «Añadir a playlist…».
- [ ] **Step 1: Tests que fallan:**
  - `search_debounce_and_drop_stale`
  - `empty_input_clears_results`
  - `search_error_shows_message`
- [ ] **Step 2–4:** FAIL → implementar → PASS.
- [ ] **Step 5: Commit** con `feat(app): catalog search view`.

### Task 4: biblioteca, detalles y acciones

**Files:** Create `crates/app/src/vm/{library.rs,detail.rs,playlist_picker.rs}` y `crates/app/src/views/{library.rs,detail.rs,playlist_picker.rs}`; Test `crates/app/tests/library_vm.rs`.

**Interfaces:**
- Consumes: `Library` (`library_playlists/albums/songs`, `playlist`, `album`, `artist`, `add_to_library`, `create_playlist`, `add_tracks_to_playlist`, `artwork_file`).
- Produces:
  - `vm::library::ListVm<T>`: `fn from_query(cached: Option<Vec<T>>) -> Self`, `fn on_update(&mut self, u: Update<Vec<T>>)`, y los estados `Loading | Shown { items, stale: bool } | Error`.
  - Vistas:
    - Playlists, Álbumes y Canciones (biblioteca), con `GridView` de tarjetas para álbumes y playlists y `ListView` para canciones;
    - detalle de álbum, playlist y artista, con «Reproducir», «Aleatorio» (deshabilitado; no es objetivo de la v1), «Añadir a la biblioteca» y «Añadir a playlist…».
  - Para reproducir, una canción de la biblioteca usa `catalog_id` si existe; si no, `id`.
  - `vm::playlist_picker`: lista las playlists editables (`can_edit`) y ofrece «Nueva playlist…» (nombre más descripción opcional) → `create_playlist` o `add_tracks_to_playlist`. Muestra un toast con el resultado; `NotEditable` da un mensaje específico.
  - Botón «Actualizar» en la cabecera, que fuerza el refresco.
- [ ] **Step 1: Tests que fallan:**
  - `stale_shown_when_refresh_fails`
  - `fresh_replaces_cached`
  - `library_song_plays_catalog_id`
  - `picker_lists_only_editable`
  - `create_playlist_then_add_flow`
- [ ] **Step 2–4:** FAIL → implementar → PASS.
- [ ] **Step 5: Commit** con `feat(app): library, detail views and playlist actions`.

### Task 5: integración con el escritorio, medición y checklist

**Files:** Create `data/io.github.atemusic.Atemusic.desktop`, `data/icons/hicolor/scalable/apps/io.github.atemusic.Atemusic.svg` (un icono original y sencillo), `packaging/install.sh` (instala el binario en `~/.local/bin` y el `.desktop` y el icono en `~/.local/share`, sin `sudo`); Modify `docs/plans/2026-11-21-phase2-manual-checklist.md` (nueva sección «Aplicación»); Create `docs/plans/2026-11-22-phase3b-findings.md`.

- [ ] **Step 1:** El `.desktop` lleva `Exec=atemusic`, `Icon=io.github.atemusic.Atemusic`, `Categories=AudioVideo;Audio;Player;` y `StartupWMClass` igual al app ID. Validarlo con `desktop-file-validate` si está instalado.
- [ ] **Step 2:** `install.sh` es idempotente, con `--uninstall`.
- [ ] **Step 3:** Añadir a la app un modo `--measure N` reutilizando `spike-cli/src/measure.rs` (moverlo a un crate común o duplicar lo mínimo) y anotar el procedimiento de medición en el checklist.
- [ ] **Step 4: Checklist «Aplicación»:**
  - primer inicio con login;
  - buscar y reproducir;
  - abrir un álbum y reproducirlo (gapless);
  - añadir un álbum a la biblioteca;
  - crear una playlist y añadirle canciones;
  - cola: reordenar y quitar;
  - controles multimedia de GNOME;
  - cerrar la ventana mientras suena;
  - medición de 10 min con `--measure 600` frente a los objetivos.
- [ ] **Step 5:** Escribir los hallazgos con lo verificado automáticamente y lo pendiente del usuario.
- [ ] **Step 6: Commit** con `feat(app): desktop entry, icon, local install script and checklist`.
