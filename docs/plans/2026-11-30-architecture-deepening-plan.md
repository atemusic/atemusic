# Profundización de la arquitectura — plan por fases

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Aplicar las 6 fases de profundización de `atemusic` sin cambiar el comportamiento visible; esta versión del plan detalla la fase 1 y deja las fases 2-6 como hitos con su puerta de diseño.

**Architecture:** Fase 1 amplía `crates/app/src/bridge.rs` (puente hilos/tokio → GTK) con tres funciones y migra a ellas las idas y vueltas a mano `async_channel::bounded(1)` + `spawn_blocking` + `glib::spawn_future_local` de las vistas.

**Tech Stack:** Rust, tokio, relm4/gtk4 (`relm4::gtk::glib`), async-channel, rusqlite (vía crates `podcasts`/`radio`).

**Spec:** `docs/plans/2026-11-30-architecture-deepening-design.md`

## Global Constraints

- Sin funciones nuevas; comportamiento y textos de aviso (toasts, `tr(...)`) idénticos.
- `cargo test --workspace` y `cargo clippy --workspace --all-targets` en verde al final de cada tarea.
- Cada fase en su propia rama/worktree (`refactor/fase-N-...`); al fusionar, borrar `target/` del worktree y el worktree.
- Comentarios y docs en español, como el resto del repo.
- Orquestador (Opus) planifica y revisa; cada tarea en sesión nueva con Haiku o Sonnet, effort medium.

## Review Focus

- Una tarea bloqueante que hace pánico: la interfaz no debe quedarse esperando; `done` recibe `None` y la vista se comporta como hoy ante fallo (mismo toast). → test en Tarea 1.
- La vista se cierra antes de que llegue el resultado: las vistas que hoy usan referencias débiles (`Weak`) deben seguir usándolas dentro de `done`; no convertir `Weak` en `Rc` fuerte. → revisión en Tareas 2-4.
- Orden de entrega: varias llamadas seguidas (p. ej. alternar favorita dos veces) — cada `done` se ejecuta una vez y en el hilo de GTK. → test en Tarea 1.
- Las llamadas «dispara y olvida» `rt.spawn_blocking(...)` sin resultado (p. ej. `ctx.rs:149`, `ctx.rs:194`, `podcast_detail.rs:131`) NO se tocan: no son el patrón.
- `app.rs` (canal de arranque con `bridge::forward_async`) NO se toca.

---

## Fase 1 — Trabajo fuera del hilo de GTK (detallada)

Rama: `refactor/fase-1-bridge`.

### Tarea 1: helpers en `bridge.rs` + tests

**Files:**
- Modify: `crates/app/src/bridge.rs`
- Modify: `crates/app/src/views/library.rs` (borrar `run_write`)
- Modify: `crates/app/src/views/playlist_picker.rs:32` (único llamador de `run_write`)
- Test: `crates/app/tests/bridge.rs` (nuevo)

**Interfaces:**
- Produces (en `app::bridge`):
  - `pub fn run_blocking<R: Send + 'static>(rt: &tokio::runtime::Handle, work: impl FnOnce() -> R + Send + 'static, done: impl FnOnce(Option<R>) + 'static)` — ejecuta `work` en el pool bloqueante de `rt`; `done` se llama exactamente una vez en el hilo de GTK; `None` si `work` hizo pánico o se canceló. Debe llamarse desde el hilo de GTK.
  - `pub fn run_async<R: Send + 'static>(rt: &tokio::runtime::Handle, fut: impl Future<Output = R> + Send + 'static, done: impl FnOnce(Option<R>) + 'static)` — igual, para un futuro en tokio.
  - `pub async fn unblock<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Option<R>` — para usar dentro de futuros que ya corren en tokio (sustituye `tokio::task::spawn_blocking(..).await.ok()`).

- [ ] **Step 1: Escribir los tests que fallan** en `crates/app/tests/bridge.rs`. Cada test crea un `tokio::runtime::Runtime` multihilo y un `glib::MainLoop` sobre `glib::MainContext::default()` (con `ctx.with_thread_default`/`acquire` si hace falta), lanza el helper y sale del loop desde `done` (con un timeout de 5 s que hace fallar el test).
  - `run_blocking_delivers_result_on_main_thread`: `work = || 21 * 2`; en `done` se comprueba `r == Some(42)` y que `std::thread::current().id()` es el del test.
  - `run_blocking_panic_gives_none`: `work = || -> i32 { panic!("boom") }`; `done` recibe `None`.
  - `run_async_delivers_result`: `fut = async { tokio::time::sleep(10ms).await; "ok" }`; `done` recibe `Some("ok")`.
  - `two_calls_each_done_once`: dos `run_blocking` seguidos; un contador `Rc<Cell<u32>>` termina en 2 y el loop sale cuando llega a 2.
  - `unblock_returns_value_and_none_on_panic`: dentro de `rt.block_on`, `unblock(|| 7).await == Some(7)` y `unblock(|| -> i32 { panic!() }).await == None`.

- [ ] **Step 2: Ejecutar y ver que fallan**
  Run: `cargo test -p app --test bridge` 
  Expected: error de compilación «cannot find function `run_blocking`».

- [ ] **Step 3: Implementar las tres funciones en `bridge.rs`.** `run_blocking`/`run_async`: `let task = rt.spawn_blocking(work)` / `rt.spawn(fut)` y `glib::spawn_future_local(async move { done(task.await.ok()) })` (el `JoinHandle` de tokio se puede esperar desde el contexto de glib, como ya hace `run_write`). `unblock`: `tokio::task::spawn_blocking(work).await.ok()`. Actualizar el doc de cabecera del módulo con una línea por función.

- [ ] **Step 4: Sustituir `run_write`** en `views/playlist_picker.rs` por `bridge::run_async(ctx.services.rt.handle(), fut, move |r| if let Some(r) = r { ... })` (mismo comportamiento: sin resultado no se hace nada) y borrar `run_write` de `views/library.rs`.

- [ ] **Step 5: Verificar**
  Run: `cargo test --workspace && cargo clippy --workspace --all-targets`
  Expected: todo en verde, los 5 tests nuevos pasan.

- [ ] **Step 6: Commit** — `refactor(app): helpers run_blocking/run_async/unblock en bridge y fuera run_write`

### Tarea 2: migrar `views/ctx.rs` y `views/actions.rs`

**Files:**
- Modify: `crates/app/src/views/ctx.rs` — `request_meta` (~78-105), `apply_save` (~117-131), `play_station_entry` (~157-172)
- Modify: `crates/app/src/views/actions.rs` — `resolve_songs` (~300-320)

**Interfaces:**
- Consumes: `bridge::run_blocking`, `bridge::run_async`, `bridge::unblock` (Tarea 1).

- [ ] **Step 1:** `request_meta`: `run_async` con el futuro actual; dentro, los dos `tokio::task::spawn_blocking(..).await.unwrap_or_default()` pasan a `unblock(..).await.unwrap_or_default()`; en `done`, `r.unwrap_or_default()` y el mismo código de `apply_meta` + listeners.
- [ ] **Step 2:** `apply_save`: `run_blocking` con `work` = `save_position(..).is_ok()` devolviendo `(ok, id)`; en `done`, `if let Some((true, id))` avisa a los listeners.
- [ ] **Step 3:** `play_station_entry`: `run_blocking(|| store.upsert(&s).is_ok())`; en `done`, `Some(true)` → `play_station`, otro caso → el mismo toast «No se pudo guardar la emisora».
- [ ] **Step 4:** `resolve_songs`: `run_async`; en `done`, `r.unwrap_or_else(|| Err(tr("Sin respuesta")))`.
- [ ] **Step 5: Verificar** — `grep -n "bounded(1)" crates/app/src/views/ctx.rs crates/app/src/views/actions.rs` sin resultados; `cargo test --workspace && cargo clippy --workspace --all-targets` en verde.
- [ ] **Step 6: Commit** — `refactor(app): ctx y actions usan bridge para salir del hilo de GTK`

### Tarea 3: migrar `views/radio.rs` y `views/podcasts.rs`

**Files:**
- Modify: `crates/app/src/views/radio.rs` — sitios en ~46, ~65, ~110 (`toggle_favorite`), ~273
- Modify: `crates/app/src/views/podcasts.rs` — sitios en ~66, ~84, ~202

**Interfaces:**
- Consumes: `bridge::run_blocking`, `bridge::run_async`, `bridge::unblock` (Tarea 1).

- [ ] **Step 1:** Cada sitio `bounded(1)` → `run_blocking` si el trabajo es solo SQLite, `run_async` (con `unblock` dentro) si mezcla red y SQLite. El cuerpo de `done` es el del `glib::spawn_future_local` actual; `Err`/canal cerrado de hoy ≡ `None`. Mantener `Weak`/`Rc` tal como están.
- [ ] **Step 2: Verificar** — `grep -n "bounded(1)\|tokio::task::spawn_blocking" crates/app/src/views/radio.rs crates/app/src/views/podcasts.rs` sin resultados; tests y clippy en verde.
- [ ] **Step 3: Commit** — `refactor(app): radio y podcasts usan bridge para salir del hilo de GTK`

### Tarea 4: migrar `views/podcast_detail.rs` y `views/search.rs`

**Files:**
- Modify: `crates/app/src/views/podcast_detail.rs` — sitios en ~192, ~213, ~240 (`toggle_subscription`), ~274, ~513
- Modify: `crates/app/src/views/search.rs` — `spawn_blocking` en ~487, ~513, ~560, ~584

**Interfaces:**
- Consumes: `bridge::run_blocking`, `bridge::run_async`, `bridge::unblock` (Tarea 1).

- [ ] **Step 1:** Igual que la Tarea 3 en `podcast_detail.rs`. Los `rt.spawn_blocking(..)` que hoy envían por canal (`send_blocking`) también pasan a `run_blocking`; los que no devuelven nada se quedan.
- [ ] **Step 2:** En `search.rs`, los `tokio::task::spawn_blocking(..).await.unwrap_or(..)` dentro de futuros pasan a `unblock(..).await.unwrap_or(..)`; si el sitio hace la ida y vuelta completa a mano, a `run_async`.
- [ ] **Step 3: Verificar** — `grep -rn "bounded(1)" crates/app/src/views` sin resultados; `grep -rn "tokio::task::spawn_blocking" crates/app/src` solo aparece dentro de `bridge.rs`; tests y clippy en verde.
- [ ] **Step 4: Commit** — `refactor(app): podcast_detail y search usan bridge para salir del hilo de GTK`

### Cierre de la fase 1 (orquestador)

- [ ] Revisión de la rama entera (`superpowers:requesting-code-review`).
- [ ] Prueba manual con el binario instalado: alternar favorita en Radio y en el buscador, suscribirse/desuscribirse en detalle de podcast, reproducir una emisora del buscador, reanudar un episodio. Regenerar el tarball de `dist/` tras integrar.
- [ ] `superpowers:finishing-a-development-branch`; borrar `target/` del worktree y el worktree.

---

## Fases 2-6 — hitos (se detallan al llegar)

Cada fase: diseño corto (conversación + grilling) → sección detallada en este plan → ejecución con el mismo flujo. No empezar una fase sin cerrar la anterior.

- **Fase 2 — Estado de suscrito/favorita.** ✅ Detallada abajo (diseño: sección «Fase 2 — diseño»).
- **Fase 3 — Datos por tipo de pista.** ✅ Detallada abajo (diseño: sección «Fase 3 — diseño»).
- **Fase 4 — `worker.rs`.** ❌ Descartada por el usuario (2026-11-30): la radio ya funciona.
- **Fase 5 — Cargador de carátulas.** ✅ Detallada abajo (diseño: sección «Fase 5 — diseño»).
- **Fase 6 — `UiCtx`.** ✅ Detallada abajo (diseño: sección «Fase 6 — diseño»).

---

## Fase 2 — Estado de suscrito/favorita (detallada)

Rama: `refactor/fase-2-follows` (worktree `../atemusic-wt/fase-2-follows`). Fase 1 fusionada en
`master` (cdac22a). Diseño: sección «Fase 2 — diseño» de `2026-11-30-architecture-deepening-design.md`.

### Review Focus (fase 2)

- Un cambio que falla (SQLite o red) NO avisa a nadie: todas las páginas siguen como estaban y
  solo la que lo pidió muestra su toast de fallo. → test en Tarea 1 (devuelve `Err`) y revisión en Tarea 2.
- Página de detalle cerrada (desapilada) con su oyente aún registrado: el oyente sujeta la página
  con `Weak` y no hace nada si no existe; nunca un `Rc` fuerte. → revisión en Tareas 3-4.
- Alternar dos veces seguidas: cada aviso lleva el valor final de su cambio (`subscribed`/
  `favorite`), no «invertir»; las páginas fijan el valor, nunca lo invierten. → test en Tarea 1.
- Desuscribirse de un programa que no está en la base (resultado de búsqueda sin guardar) no
  falla y avisa con `subscribed: false`. → test en Tarea 1.
- Suscribirse desde el detalle y volver atrás: la rejilla de suscritos se actualiza una vez por el
  aviso (no hace falta recargar a mano en el `done`). → prueba manual.

### Tarea 1: módulo `vm/follows.rs` + tests

**Files:**
- Create: `crates/app/src/vm/follows.rs`
- Modify: `crates/app/src/vm/mod.rs` (añadir `pub mod follows;`)
- Test: `crates/app/tests/follows.rs` (nuevo)

**Interfaces:**
- Produces (en `app::vm::follows`):
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub enum FollowChange { Show { id: String, subscribed: bool }, Station { id: String, favorite: bool } }`
  - `#[derive(Clone, Debug)] pub enum SubscribeTarget { Hit(podcasts::SearchHit), Stored(String /* show_id */) }` con `pub fn show_id(&self) -> String` (`Hit` → `podcasts::model::show_id(&hit.feed_url)`).
  - `pub async fn set_subscribed(svc: &podcasts::Podcasts, target: SubscribeTarget, want: bool) -> Result<FollowChange, podcasts::NetError>` — `want && Hit(h)` → `svc.subscribe(&h).await` (descarga el feed) y el id es el del `Show` devuelto; en otro caso `store().set_subscribed(&target.show_id(), want)` fuera del reactor con `crate::bridge::unblock`, y `None` de `unblock` → `Err(NetError::Http("tarea cancelada".into()))` (el texto que usa hoy `search.rs`). Errores de SQLite con `NetError::from`.
  - `pub fn set_favorite(svc: &radio::Radio, st: &radio::model::Station, want: bool) -> Result<FollowChange, radio::RadioError>` — síncrona (SQLite); envuelve `svc.set_favorite(st, want)`.
- Doc de cabecera del módulo: «único sitio que cambia suscripción/favorita; no muestra avisos ni conoce páginas».

- [ ] **Step 1: Tests que fallan** en `crates/app/tests/follows.rs` (tokio `#[tokio::test]`; servicios con `Store::open_in_memory()` como en `tests/shutdown.rs:40-44`; feed servido con `wiremock` devolviendo `include_bytes!("../../podcasts/tests/fixtures/normal.xml")` en `/feed.xml`):
  - `subscribe_from_hit_fetches_feed_and_reports_show`: `set_subscribed(&p, Hit(hit), true)` → `Ok(FollowChange::Show { id, subscribed: true })` con `id == show_id(&hit.feed_url)` y `store.subscribed_shows()` contiene ese id.
  - `unsubscribe_hit_reports_false`: tras suscribir, `set_subscribed(&p, Hit(hit), false)` → `Ok(Show { subscribed: false, .. })` y `subscribed_shows()` vacío.
  - `stored_resubscribe_without_network`: tras desuscribir, `set_subscribed(&p, Stored(id), true)` → `Ok(Show { subscribed: true })` sin ninguna petición nueva al servidor (`MockServer::received_requests()` no crece).
  - `unsubscribe_unknown_show_is_ok`: `Stored("no-existe")`, `want=false` → `Ok(Show { id: "no-existe", subscribed: false })`.
  - `subscribe_hit_network_error_is_err`: servidor que devuelve 500 en `/feed.xml` → `Err(_)` y `subscribed_shows()` vacío.
  - `favorite_toggle_reports_final_value`: `set_favorite(&r, &st, true)` → `Ok(Station { id: st.id, favorite: true })`, `store.favorites()` lo contiene; luego `false` → `Ok(Station { favorite: false })` y `favorites()` vacío.
- [ ] **Step 2:** `cargo test -p app --test follows` → falla al compilar (`vm::follows` no existe).
- [ ] **Step 3:** Implementar `vm/follows.rs` según Interfaces.
- [ ] **Step 4:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos.
- [ ] **Step 5: Commit** — `feat(app): vm::follows, único sitio que cambia suscripción y favorita`

### Tarea 2: `UiCtx` reparte los avisos; el buscador lo usa

**Files:**
- Modify: `crates/app/src/views/ctx.rs` (oyentes + dos acciones)
- Modify: `crates/app/src/views/search.rs` (`toggle_subscription`, `set_favorite`, y oyente en el `register`/creación de la página donde viven `subs`/`favs`, ~144)

**Interfaces:**
- Consumes: `vm::follows::{FollowChange, SubscribeTarget, set_subscribed, set_favorite}` (Tarea 1); `bridge::{run_async, run_blocking}`.
- Produces (en `UiCtx`):
  - `pub fn on_follow(&self, f: impl Fn(&FollowChange) + 'static)` — varios oyentes, como `on_progress`.
  - `pub fn set_subscribed(self: &Rc<Self>, target: SubscribeTarget, want: bool, done: impl FnOnce(Option<Result<FollowChange, podcasts::NetError>>) + 'static)` — `run_async`; si `Some(Ok(ch))` avisa a todos los oyentes con `&ch` y **después** llama a `done`.
  - `pub fn set_favorite(self: &Rc<Self>, st: radio::model::Station, want: bool, done: impl FnOnce(Option<Result<FollowChange, radio::RadioError>>) + 'static)` — igual con `run_blocking`.

- [ ] **Step 1:** Añadir a `UiCtx` el campo de oyentes `follow_listeners` (mismo tipo/patrón que `progress_listeners`) y los tres métodos.
- [ ] **Step 2:** `search.rs::toggle_subscription` → `ctx.set_subscribed(SubscribeTarget::Hit(hit), subscribe, done)`; el `done` conserva exactamente los toasts actuales («Suscrito» / «Suscripción cancelada» / `net_error_text(&e, NetAction::Search)` / «Sin respuesta») y **ya no** toca la celda (`cell.set`).
- [ ] **Step 3:** `search.rs::set_favorite` → `ctx.set_favorite(st, want, done)`; `done` conserva «Añadida a favoritas» / «Quitada de favoritas» / «No se pudo guardar la emisora» y ya no toca la celda.
- [ ] **Step 4:** Donde se crean `subs`/`favs` (~144), registrar un oyente que sujete `Weak` de ambos `RowFlags` y haga `subs.seed(&id, subscribed)` / `favs.seed(&id, favorite)`.
- [ ] **Step 5:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos. Si los warnings preexistentes de `search.rs` (~458, ~537, «very complex type») desaparecen solos, mejor; no los persigas.
- [ ] **Step 6: Commit** — `refactor(app): UiCtx reparte los cambios de suscripción/favorita; el buscador los usa`

### Tarea 3: detalle de podcast y rejilla de podcasts escuchan

**Files:**
- Modify: `crates/app/src/views/podcast_detail.rs` (`toggle_subscription` ~226; oyente junto al de `on_progress` ~482)
- Modify: `crates/app/src/views/podcasts.rs` (oyente en `register` ~154)

**Interfaces:**
- Consumes: `UiCtx::{set_subscribed, on_follow}`, `vm::follows::{FollowChange, SubscribeTarget}` (Tareas 1-2).

- [ ] **Step 1:** `podcast_detail::toggle_subscription` → `ctx.set_subscribed(target, !subscribed, done)` con `target = SubscribeTarget::Hit(h)` si hay `self.hit`, si no `Stored(self.show_id.clone())`. En `done`: `page.subscribe.set_sensitive(true)` **siempre** que la página exista (también con `None`: arreglo pendiente de la fase 1); con `None` o `Err` → toast «No se pudo cambiar la suscripción»; si fue bien y se ha suscrito → `navigation.pop` como hoy. El `reload()` tras desuscribirse sale del `done`: lo hace el oyente.
- [ ] **Step 2:** Oyente en `open` (junto al de `on_progress`, con `Weak`): `FollowChange::Show { id, .. }` con `id == page.show_id` → `page.reload()`.
- [ ] **Step 3:** Oyente en `podcasts::register` (con el mismo `Rc`/`Weak` que ya usa esa página): `FollowChange::Show { .. }` y `mode_for(&p.entry.text()) == GridMode::Subscribed` → `p.load_subscribed()`.
- [ ] **Step 4:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos.
- [ ] **Step 5: Commit** — `refactor(app): detalle y rejilla de podcasts siguen los cambios de suscripción`

### Tarea 4: Radio escucha

**Files:**
- Modify: `crates/app/src/views/radio.rs` (`toggle_favorite` ~99; oyente en `register` ~279)

**Interfaces:**
- Consumes: `UiCtx::{set_favorite, on_follow}`, `vm::follows::FollowChange` (Tareas 1-2).

- [ ] **Step 1:** `toggle_favorite` → `ctx.set_favorite(st, want, done)`; `done` solo muestra «No se pudo guardar la emisora» si no fue `Some(Ok(_))`. La recarga/mutación de tarjeta sale del `done`.
- [ ] **Step 2:** Oyente en `register`: `FollowChange::Station { id, favorite }` → en modo Favoritas `load_favorites()`; si no, recorrer `store` y fijar `favorite = favorite` en la tarjeta con ese `id` (el bucle que hoy está en `toggle_favorite`).
- [ ] **Step 3:** Verificar: `grep -n "set_favorite\|set_subscribed" crates/app/src/views` solo muestra llamadas a `ctx.set_favorite`/`ctx.set_subscribed` (ninguna directa a servicios o store); `cargo test --workspace && cargo clippy --workspace --all-targets` verde.
- [ ] **Step 4: Commit** — `refactor(app): Radio sigue los cambios de favorita`

### Cierre de la fase 2 (orquestador)

- [ ] Revisión de la rama entera.
- [ ] Prueba manual con binario instalado (regenerar `dist/` tras integrar): suscribirse en el buscador → abrir el detalle (botón al día) y la rejilla de suscritos (aparece); desuscribirse desde el detalle → el menú del resultado en el buscador dice «Suscribirse»; favorita en el buscador → Radio (Favoritas) la muestra; quitarla en Radio → el menú del buscador dice «Añadir a favoritas»; los toasts de siempre.
- [ ] `finishing-a-development-branch`; borrar `target/` del worktree y el worktree.

---

## Fase 3 — Datos por tipo de pista (detallada)

Rama: `refactor/fase-3-media` (worktree `../atemusic-wt/fase-3-media`). Fases 1-2 en `master`
(b38cb13). Diseño: sección «Fase 3 — diseño».

### Review Focus (fase 3)

- Ids raros (`"ep:"` vacío, `"radio:"` vacío, `"123"`, un id de Apple con dos puntos): `kind_of`
  debe coincidir exactamente con `episode_of`/`station_of` de hoy (los reutiliza, no reimplementa el
  prefijo). → test en Tarea 1.
- Episodio o emisora que no está en la base: se omite del lote (barra/cola) y MPRIS devuelve `None`,
  como hoy. → test en Tarea 1.
- Episodio sin duración → `Duration::ZERO`; emisora → `Duration::ZERO`. → test en Tarea 1.
- Lote mixto (Apple + episodios + emisoras) en `request_meta`: los de Apple no pasan por SQLite y los
  locales no van a `library`. → revisión en Tarea 2.
- MPRIS de una pista de Apple sigue saliendo de `LibraryMeta` (carátula cacheada), no de la
  conversión. → revisión en Tarea 2.

### Tarea 1: módulo `vm/media.rs` + tests

**Files:**
- Create: `crates/app/src/vm/media.rs`
- Modify: `crates/app/src/vm/mod.rs` (`pub mod media;`)
- Test: `crates/app/tests/media.rs` (nuevo)

**Interfaces:**
- Produces (en `app::vm::media`):
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum MediaKind<'a> { Apple(&'a str), Episode(&'a str /* episode id */), Station(&'a str /* station id */) }`
  - `pub fn kind_of(id: &str) -> MediaKind<'_>` — `podcasts::model::episode_of(id)` → `Episode`; si no, `radio::model::station_of(id)` → `Station`; si no, `Apple(id)`.
  - `pub fn plain_art(url: impl Into<String>) -> library::Artwork` — `Artwork { url, width: 0, height: 0 }` (URL sin plantilla).
  - `#[derive(Clone)] pub struct LocalMeta { podcasts: Arc<podcasts::store::Store>, radio: Arc<radio::store::Store> }` con `pub fn new(podcasts: Arc<podcasts::store::Store>, radio: Arc<radio::store::Store>) -> Self`.
  - `impl LocalMeta { pub fn meta(&self, id: &str) -> Option<library::TrackMeta>; pub fn meta_batch(&self, ids: &[String]) -> HashMap<String, library::TrackMeta> }` — bloqueantes (SQLite). `Apple` → `None`/omitido. Reglas exactas de hoy (copiar de `vm/podcast_meta.rs` y `vm/radio_meta.rs`): episodio → `title = ep.title`, `artist = album = título del programa` (vacío si no hay programa), `duration = ep.duration.unwrap_or_default()`, `artwork = plain_art(ep.artwork_url o el del programa)`; emisora → `title = artist = name`, `album = "Radio"`, `duration = ZERO`, `artwork = plain_art(favicon_url)`. El `id` del `TrackMeta` es el id de pista completo (con prefijo).
  - `pub fn track_info(m: &library::TrackMeta) -> mpris::TrackInfo` — `title`, `artist`, `album` iguales; `art_url = m.artwork.as_ref().map(|a| a.url.clone())`. Doc: solo para pistas locales (las de Apple llevan plantilla y van por `LibraryMeta`).

- [ ] **Step 1: Tests que fallan** en `crates/app/tests/media.rs` (helpers `show`/`episode`/`station` copiados de `tests/podcast_vm.rs:14-40` y `tests/radio_vm.rs:10-24`):
  - `kind_of_matches_prefix_helpers`: para cada id de `["ep:e1", "ep:", "radio:s1", "radio:", "123", "pl.u-abc", "a:b"]`, `kind_of` da `Episode(x)` sii `episode_of` da `Some(x)`, `Station(x)` sii `station_of` da `Some(x)`, y si no `Apple(id)`.
  - `episode_meta_uses_show_title_and_art_fallback`: el test actual de `tests/podcast_vm.rs:43` reescrito contra `LocalMeta::meta_batch` (mismas aserciones, incluido que `nope` se omite).
  - `station_meta_uses_name_and_favicon`: el test actual de `tests/radio_vm.rs:27` contra `meta_batch` (mismas aserciones, con ids `ep:1` y `123` omitidos).
  - `episode_without_duration_is_zero`: episodio con `duration: None` → `Duration::ZERO`.
  - `mixed_batch_skips_apple_and_missing`: `meta_batch(["123", "ep:e1", "radio:s1", "ep:nope"])` → solo `ep:e1` y `radio:s1`.
  - `mpris_matches_bar_for_episode_and_station`: para `ep:e2` (sin carátula propia, con la del programa) y `radio:s1`, `track_info(&meta(id).unwrap())` da `title/artist/album` iguales a los del `TrackMeta` y `art_url` = URL de la carátula (`"https://x/show.jpg"`, favicon); `meta("ep:nope")` es `None`.
- [ ] **Step 2:** `cargo test -p app --test media` → falla al compilar (`vm::media` no existe).
- [ ] **Step 3:** Implementar `vm/media.rs` según Interfaces (sin tocar todavía `podcast_meta.rs`/`radio_meta.rs`/`mpris_meta.rs`).
- [ ] **Step 4:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos.
- [ ] **Step 5: Commit** — `feat(app): vm::media, tipo de pista y datos locales en un solo sitio`

### Tarea 2: migrar los llamadores y borrar los resolutores duplicados

**Files:**
- Modify: `crates/app/src/views/ctx.rs` (`request_meta`, ~78-110)
- Modify: `crates/app/src/mpris_meta.rs` (`CompositeMeta` usa `LocalMeta` + `track_info`; borrar `episode_info`/`station_info`)
- Modify: `crates/app/src/vm/player.rs:143,339` (`kind_of`)
- Delete: `crates/app/src/vm/podcast_meta.rs`, `crates/app/src/vm/radio_meta.rs` (y sus `pub mod` en `vm/mod.rs`)
- Modify: `crates/app/tests/podcast_vm.rs` (borrar `episode_meta_uses_show_title_and_art_fallback` y `mpris_episode_info_uses_http_art_with_show_fallback` y sus imports), `crates/app/tests/radio_vm.rs` (borrar `station_meta_uses_name_and_favicon` y su import) — ya cubiertos en `tests/media.rs`.

**Interfaces:**
- Consumes: `vm::media::{MediaKind, kind_of, LocalMeta, track_info}` (Tarea 1).
- `CompositeMeta::new` conserva su firma actual (la llama `views/player_bar.rs:502`); dentro construye `LocalMeta::new(store, radio)`.

- [ ] **Step 1:** `request_meta`: partir `asked` en `apple` (`kind_of` = `Apple`) y `local` (el resto); en el futuro de `run_async`, `library.track_meta_batch(&apple)` si no está vacío y, si `local` no está vacío, **un solo** `unblock(move || local_meta.meta_batch(&local))`; mismo `done`.
- [ ] **Step 2:** `CompositeMeta`: guarda `LocalMeta`; `meta(id)` → `match kind_of(id) { MediaKind::Apple(_) => self.library.meta(id), _ => self.local.meta(id).map(|m| track_info(&m)) }`.
- [ ] **Step 3:** `vm/player.rs`: `radio::model::station_of(id).is_some()` → `matches!(kind_of(id), MediaKind::Station(_))` en los dos sitios.
- [ ] **Step 4:** Borrar los módulos y tests duplicados indicados en Files.
- [ ] **Step 5: Verificar** — `grep -rn "episode_meta\|station_meta\|episode_info\|station_info" crates/app` sin resultados; `grep -n "station_of\|episode_of" crates/app/src/views/ctx.rs crates/app/src/mpris_meta.rs crates/app/src/vm/player.rs` sin resultados; `cargo test --workspace && cargo clippy --workspace --all-targets` verde, sin warnings nuevos.
- [ ] **Step 6: Commit** — `refactor(app): barra, cola y MPRIS resuelven pistas locales con vm::media`

### Tarea 3: `plain_art` en las vistas

**Files:**
- Modify: `crates/app/src/views/podcast_detail.rs:~112`, `views/podcasts.rs:~35`, `views/radio.rs:~188`, `views/search.rs:~137-138`

**Interfaces:**
- Consumes: `vm::media::plain_art` (Tarea 1).

- [ ] **Step 1:** Sustituir cada `Artwork { url: X, width: 0, height: 0 }` por `plain_art(X)`; quitar imports de `Artwork` que queden sin uso.
- [ ] **Step 2: Verificar** — `grep -rn "width: 0, height: 0" crates/app/src` → solo dentro de `vm/media.rs`; `cargo test --workspace && cargo clippy --workspace --all-targets` verde.
- [ ] **Step 3: Commit** — `refactor(app): las vistas crean carátulas sin plantilla con plain_art`

### Cierre de la fase 3 (orquestador)

- [ ] Revisión de la rama entera.
- [ ] Prueba manual con binario instalado (regenerar `dist/` tras integrar): barra, cola y notificación/controles MPRIS de una canción, un episodio y una emisora (título, artista, carátula y «En directo» en la cola) — iguales que antes.
- [ ] `finishing-a-development-branch`; borrar `target/` del worktree y el worktree.

---

## Fase 6 — `UiCtx`: oyentes y motor (detallada)

Rama: `refactor/fase-6-uictx` (worktree `../atemusic-wt/fase-6-uictx`). Fases 1-3 en `master`
(8a5ac34). Diseño: sección «Fase 6 — diseño».

### Review Focus (fase 6)

- Oyente que se apunta (o apunta a otro) mientras se reparte un aviso: no hay pánico y el nuevo
  no recibe el aviso en curso. → test en Tarea 1.
- Dueño de un oyente `add_weak` destruido: el oyente no se llama y desaparece de la lista en el
  siguiente `notify` (`len()` baja). → test en Tarea 1.
- Orden de aviso: los oyentes se llaman en el orden en que se apuntaron (la barra y la cola
  dependen de ello hoy). → test en Tarea 1.
- Ficha de podcast abierta y cerrada N veces: no crecen los oyentes de `progress`/`follow`. →
  revisión en Tarea 2.
- Sin motor (sin CDM o sin audio): todas las vías de «reproducir» muestran el mismo aviso con el
  motivo. → revisión en Tarea 3 + prueba manual no aplicable (requiere quitar el CDM): revisión.

### Tarea 1: `listeners.rs` + tests

**Files:**
- Create: `crates/app/src/listeners.rs`
- Modify: `crates/app/src/lib.rs` (`pub mod listeners;`)
- Test: `crates/app/tests/listeners.rs` (nuevo)

**Interfaces:**
- Produces (en `app::listeners`):
  - `pub struct Listeners<T: ?Sized + 'static>` (interior: `RefCell<Vec<Rc<dyn Fn(&T) -> bool>>>`; `true` = sigue vivo). `impl<T: ?Sized> Default`.
  - `pub fn add(&self, f: impl Fn(&T) + 'static)` — vive para siempre.
  - `pub fn add_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &T) + 'static)` (corregido en la Tarea 2: el oyente recibe `&Rc<P>` porque los métodos de las páginas son `self: &Rc<Self>`) — guarda `Rc::downgrade(owner)`; si `upgrade()` falla devuelve `false` (se poda).
  - `pub fn notify(&self, v: &T)` — copia la lista (clonar los `Rc`) soltando el `borrow` antes de llamar; llama en orden de alta; después quita los que devolvieron `false` (con `retain` por puntero, `Rc::ptr_eq`, para no perder oyentes añadidos durante el aviso).
  - `pub fn len(&self) -> usize` y `pub fn is_empty(&self) -> bool`.
- Doc del módulo: hilo único (no `Send`), pensado para el hilo de GTK pero sin depender de GTK.

- [ ] **Step 1: Tests que fallan** en `crates/app/tests/listeners.rs`:
  - `notifies_in_registration_order`: tres `add` que empujan 1, 2, 3 a un `Rc<RefCell<Vec<i32>>>`; tras `notify(&())` el vector es `[1, 2, 3]`.
  - `weak_listener_is_pruned_when_owner_dropped`: `add_weak(&owner, ..)` con un contador; `notify` → cuenta 1; `drop(owner)`; `notify` → cuenta sigue 1 y `len() == 0`.
  - `add_during_notify_does_not_panic_and_skips_current`: el oyente A, cada vez que se le llama, hace `add` de un oyente B que suma 1 a un contador (vía un `Rc<Listeners<()>>` clonado). Primer `notify`: sin pánico, contador 0, `len() == 2`. Segundo `notify`: contador 1 (solo el B del primer aviso), `len() == 3`.
  - `unsized_payload_works`: `Listeners<[String]>` y `Listeners<str>` aceptan `notify(&ids[..])` / `notify("x")`.
- [ ] **Step 2:** `cargo test -p app --test listeners` → falla al compilar.
- [ ] **Step 3:** Implementar según Interfaces.
- [ ] **Step 4:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos.
- [ ] **Step 5: Commit** — `feat(app): Listeners, oyentes con poda de los muertos y seguros ante altas durante un aviso`

### Tarea 2: `UiCtx` usa `Listeners`

**Files:**
- Modify: `crates/app/src/views/ctx.rs` (los cuatro campos y sus métodos; `apply_save`, `notify_follow`, `dispatch`, `request_meta`)
- Modify: `crates/app/src/views/podcast_detail.rs` (~476-490: los dos oyentes de `open` pasan a `_weak`)

**Interfaces:**
- Consumes: `app::listeners::Listeners` (Tarea 1).
- Produces (en `UiCtx`, firmas existentes se conservan):
  - `on_engine_event(&self, f: impl Fn(&Event) + 'static)`, `on_meta(&self, f: impl Fn(&[String]) + 'static)`, `on_progress(&self, f: impl Fn(&str) + 'static)`, `on_follow(&self, f: impl Fn(&FollowChange) + 'static)` — igual que hoy (sobre `add`).
  - Nuevos: `on_progress_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &str) + 'static)` y `on_follow_weak<P: 'static>(&self, owner: &Rc<P>, f: impl Fn(&Rc<P>, &FollowChange) + 'static)`.
  - Campos: `listeners: Listeners<Event>`, `meta_listeners: Listeners<[String]>`, `progress_listeners: Rc<Listeners<str>>` (el `Rc` sigue haciendo falta: `apply_save` lo mueve a su `done`), `follow_listeners: Listeners<FollowChange>`. Se borran los alias `Listener`, `MetaListener`, `ProgressListener`, `FollowListener` y `notify_follow` (usar `follow_listeners.notify`).

- [ ] **Step 1:** Cambiar campos, constructores y bucles a `Listeners` (cada bucle `for l in x.borrow().iter() { l(v) }` → `x.notify(v)`).
- [ ] **Step 2:** `podcast_detail::open`: `ctx.on_progress_weak(&page, |p, id| p.on_progress(id))` y `ctx.on_follow_weak(&page, |p, ch| if let FollowChange::Show { id, .. } = ch { if *id == p.show_id { p.reload() } })`; borrar los `Rc::downgrade` manuales de esos dos oyentes.
- [ ] **Step 3:** `cargo test --workspace && cargo clippy --workspace --all-targets` → verde, sin warnings nuevos.
- [ ] **Step 4: Commit** — `refactor(app): UiCtx reparte avisos con Listeners; la ficha de podcast no deja oyentes muertos`

### Tarea 3: un solo camino al motor

**Files:**
- Modify: `crates/app/src/views/ctx.rs` (`engine_or_toast`, `send`; `play_station`, `play_episode`)
- Modify: `crates/app/src/views/player_bar.rs` (borrar `send_command` ~34-39 y su mención en el doc del módulo ~4; usos internos → `ctx.send`)
- Modify: `crates/app/src/views/actions.rs`, `views/detail.rs`, `views/queue.rs` (`send_command(&c, cmd)` → `c.send(cmd)`; quitar imports)
- Modify: `crates/app/src/views/podcast_detail.rs::play` (~181: quitar la comprobación de motor; llama a `play_episode`)

**Interfaces:**
- Produces (en `UiCtx`):
  - `pub fn engine_or_toast(&self) -> Option<EngineHandle>` — `Some(engine.clone())`, o toast `playback_unavailable().unwrap_or_else(|| tr("Reproducción no disponible"))` y `None`.
  - `pub fn send(&self, cmd: Command)` — `if let Some(e) = self.engine_or_toast() { e.send(cmd) }`.
- `play_station` y `play_episode` empiezan con `let Some(engine) = self.engine_or_toast() else { return };`. `resume_if_needed` NO (no es una acción del usuario; sigue con `self.services.engine.clone()` sin aviso).

- [ ] **Step 1:** Implementar `engine_or_toast` y `send`; migrar `play_station` y `play_episode`.
- [ ] **Step 2:** Borrar `send_command` de `player_bar.rs` y migrar sus usos (`player_bar.rs`, `actions.rs`, `detail.rs`, `queue.rs`); simplificar `podcast_detail::play`.
- [ ] **Step 3: Verificar** — `grep -rn "send_command" crates/app` sin resultados; `grep -rn "Reproducción no disponible" crates/app/src` solo en `views/ctx.rs` (una vez) y en `app.rs` (banner y diálogo, que no se tocan); `cargo test --workspace && cargo clippy --workspace --all-targets` verde, sin warnings nuevos.
- [ ] **Step 4: Commit** — `refactor(app): un solo camino al motor (UiCtx::engine_or_toast/send)`

### Cierre de la fase 6 (orquestador)

- [ ] Revisión de la rama entera; fusionar en `master` (sin preguntar); borrar `target/` del worktree y el worktree; pasar a la fase 5.

---

## Fase 5 — Cargador de carátulas (detallada)

Rama: `refactor/fase-5-art` (worktree `../atemusic-wt/fase-5-art`). Fases 1-3 y 6 en `master`
(841b65c). Diseño: sección «Fase 5 — diseño».

### Review Focus (fase 5)

- Fila reciclada de una lista (`unbind` → `bind` con otra pista): nunca se pinta la carátula de la
  pista anterior; `cancel_art` borra la clave para que el siguiente `bind` recargue. → revisión T2-T3.
- Pedir la misma carátula al mismo tamaño dos veces seguidas (la barra y la cola repintan a menudo):
  no se cancela ni se recarga; no parpadea. → revisión T2-T3.
- Pasar de una carátula a `None`: el widget queda en su «vacío» de hoy (icono
  `audio-x-generic-symbolic` en barra/cola/buscador; sin imagen en `Picture`; avatar sin imagen
  propia). → revisión T2-T3.
- Tamaño pedido idéntico al de hoy en cada sitio (mismo `px`). → revisión T2-T3.
- El cargador conserva LRU ≤ 64, máx. 6 descargas, decodificación fuera del hilo de GTK. → revisión T1.

### Tarea 1: mover el cargador y `shrink_artwork`

**Files:**
- Create: `crates/app/src/artwork.rs` (`shrink_artwork` + el test `shrink_artwork_bounds_the_image_to_px` que hoy está en `player_bar.rs`), `crates/app/src/views/art.rs` (todo el bloque «---- carátulas ----» de `player_bar.rs`: `TexKey`, `TEXTURES`, `cache_get/put`, `TEXTURE_CACHE_MAX`, `ART_DOWNLOADS`, `art_slots`, `ArtTask`, `ART_TASK_KEY`, `attach_art_task`, `cancel_art_task`, `decode_art`, `load_art`).
- Modify: `crates/app/src/lib.rs` (`pub mod artwork;`), `crates/app/src/views/mod.rs` (`pub mod art;` o `pub(crate)`, como los demás), `views/player_bar.rs` (borrar el bloque y su mención en el doc de cabecera), `runtime.rs:140` (`crate::artwork::shrink_artwork`), y los imports de `views/library.rs`, `views/search.rs`, `views/queue.rs`, `views/profile.rs` (`player_bar::X` → `art::X`).

**Interfaces:**
- Produces: `crate::artwork::shrink_artwork(bytes: Vec<u8>, px: u32) -> Option<Vec<u8>>`; en `views::art`: `pub struct ArtTask`, `pub fn attach_art_task(..)`, `pub fn cancel_art_task(..)`, `pub fn load_art(ctx: &Ctx, art: &Artwork, px: u32, done: impl FnOnce(Option<gdk::Texture>) + 'static) -> Option<ArtTask>` — mismas firmas y cuerpos que hoy en `player_bar.rs`. `BAR_ART_PX` se queda en `player_bar.rs`.

- [ ] **Step 1:** Mover el código (sin cambiar cuerpos) y ajustar imports y `mod`.
- [ ] **Step 2: Verificar** — `grep -rn "player_bar::\(load_art\|attach_art_task\|cancel_art_task\|shrink_artwork\|ArtTask\)" crates/app` sin resultados; `grep -n "views::" crates/app/src/runtime.rs` sin resultados; `cargo test --workspace && cargo clippy --workspace --all-targets` verde (el test de `shrink_artwork` sigue pasando, ahora en `artwork.rs`), sin warnings nuevos.
- [ ] **Step 3: Commit** — `refactor(app): el cargador de carátulas sale de la barra (views::art) y shrink_artwork de las vistas`

### Tarea 2: `ArtTarget`, `show_art`, `cancel_art`; biblioteca y buscador

**Files:**
- Modify: `crates/app/src/views/art.rs` (añadir lo de abajo)
- Modify: `views/library.rs` (borrar `load_art`/`cancel_art` ~42-72), y sus llamadores: `views/library.rs`, `views/radio.rs`, `views/podcasts.rs`, `views/podcast_detail.rs`, `views/detail.rs`, `views/sidebar.rs`
- Modify: `views/search.rs` (borrar su `load_art` ~617-630; en `bind` las 4 líneas de cancelar/vaciar/limpiar nombre + `load_art` → una llamada a `show_art`; `unbind` → `cancel_art`)

**Interfaces:**
- Consumes: `views::art::{load_art, attach_art_task, cancel_art_task}` (Tarea 1).
- Produces (en `views::art`):
  - `pub trait ArtTarget: IsA<gtk::Widget> { fn set_texture(&self, t: &gdk::Texture); fn set_empty(&self); }` con impls: `gtk::Picture` → `set_paintable(Some(t))` / `set_paintable(None::<&gdk::Paintable>)`; `gtk::Image` → `set_paintable(Some(t))` / `set_paintable(gdk::Paintable::NONE)` + `set_icon_name(Some("audio-x-generic-symbolic"))`; `adw::Avatar` → `set_custom_image(Some(t))` / `set_custom_image(None::<&gdk::Paintable>)`.
  - `pub fn show_art<W: ArtTarget>(ctx: &Ctx, w: &W, art: Option<&Artwork>, px: u32)` — `key = format!("{}@{px}", art.url)` (o `""` si `None`); si `w.widget_name() == key` y `key` no está vacío → no hace nada; si no: `cancel_art_task(w)`, `w.set_empty()`, `w.set_widget_name(&key)`; si hay `art`, `load_art` con un `done` que, con `Weak` del widget, solo pinta si el `widget_name` sigue siendo `key`; `attach_art_task(w, task)`. (Si `load_art` devuelve `None` porque estaba en la LRU, `done` ya pintó.)
  - `pub fn cancel_art<W: ArtTarget>(w: &W)` — `cancel_art_task(w)` y `w.set_widget_name("")`.
- Los llamadores de `library::load_art(ctx, &pic, art, size)` pasan a `art::show_art(ctx, &pic, art, art_px(size, pic.scale_factor()))` (exactamente el `px` que calculaba el envoltorio); `library::cancel_art(&pic)` → `art::cancel_art(&pic)`. El buscador usa `art_px(ART_SIZE, image.scale_factor())`.

- [ ] **Step 1:** Añadir `ArtTarget`, impls, `show_art`, `cancel_art`.
- [ ] **Step 2:** Migrar biblioteca (y los llamadores de sus envoltorios) y buscador; borrar los envoltorios.
- [ ] **Step 3: Verificar** — `grep -rn "library::load_art\|library::cancel_art\|fn load_art\|fn cancel_art" crates/app/src/views` solo encuentra `art.rs`; `cargo test --workspace && cargo clippy --workspace --all-targets` verde, sin warnings nuevos.
- [ ] **Step 4: Commit** — `refactor(app): show_art, una sola forma de mostrar carátulas (biblioteca y buscador)`

### Tarea 3: cola, barra y perfil usan `show_art`

**Files:**
- Modify: `views/queue.rs` (`bind_row` ~262-285: la clave `w.key` y su lógica → `show_art(&w.ctx, &w.art, row.art.as_ref(), art_px(ART_SIZE, w.art.scale_factor()))`; quitar el campo `key` de `RowWidgets` si queda sin uso; `unbind` ~124 → `cancel_art(&w.art)`)
- Modify: `views/player_bar.rs` (`Bar`: campos `art_key`/`art_task` y su lógica ~222-238 → `show_art(&self.ctx, &self.art, art.as_ref(), art_px(BAR_ART_PX as i32 - 16, self.art.scale_factor()))`)
- Modify: `views/profile.rs` (~28-53: `last_art` y su lógica → `show_art(&ctx, sidebar.avatar(), art.as_ref(), AVATAR_PX * sidebar.avatar().scale_factor().max(1) as u32)`)

**Interfaces:**
- Consumes: `views::art::{show_art, cancel_art}` (Tarea 2).

- [x] **Step 1:** Migrar los tres sitios; quitar campos e imports que queden sin uso.
- [x] **Step 2: Verificar** — `grep -rn "attach_art_task\|cancel_art_task\|art::load_art" crates/app/src/views` solo en `art.rs`; `cargo test --workspace && cargo clippy --workspace --all-targets` verde, sin warnings nuevos.
- [x] **Step 3: Commit** — `refactor(app): cola, barra y perfil muestran carátulas con show_art`

### Cierre de la fase 5 (orquestador)

- [ ] Revisión de la rama entera; fusionar en `master`; borrar `target/` del worktree y el worktree; build final (`packaging/make-dist.sh`).
