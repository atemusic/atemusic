# «Crear emisora» y stations — Plan de implementación

> **Para agentes:** ejecutar tarea a tarea (una sesión nueva por tarea, secuencial). Los pasos usan casillas `- [ ]`. Skills: `superpowers:test-driven-development`, `superpowers:verification-before-completion`.

**Objetivo:** «Crear emisora» desde canción/artista/álbum con cola que se rellena sola con `next-tracks`, y stations visibles/reproducibles en Home y Recientes.

**Arquitectura:** `am-api` expone 3 llamadas nuevas; `library` las pasa tal cual; un gestor puro `StationRunner` (en `app/vm/station.rs`) decide cuándo pedir lotes; `UiCtx` lo conecta con el motor (`player` no cambia).

**Stack:** Rust workspace, tokio, GTK4/relm4, `async_trait`, serde_json.

**Spec:** `docs/plans/2026-12-02-stations-design.md` · Hechos del spike: `docs/plans/2026-12-02-stations-findings.md`.

## Global Constraints
- Rama `feat/stations` (ya creada). Un commit por tarea, en español, terminado en `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Sin push.
- Textos de UI en español vía `crate::tr::tr`.
- `crates/player` NO se modifica.
- Nunca imprimir ni guardar tokens ni respuestas crudas con datos personales; los fixtures van recortados y con ids ficticios.
- Umbral de relleno = **3** canciones por delante; lote de Apple = 2; reintento único por fallo.
- El POST a `next-tracks` va a `{amp_base}/me/stations/next-tracks/{station_id}` sin body útil (se envía `{}`).
- Radios en directo (`isLive`/`kind=streaming`) fuera de alcance: se filtran.
- Sin artefactos viejos: no commitear `target/`; no tocar `home-debug.txt`.
- Verificación de cada tarea: `cargo test -p <crates tocados>` y `cargo build --workspace` en verde.

## Review Focus
- `next-tracks` devuelve canciones ya en cola → se filtran duplicados (test en T3).
- Un `QueueChanged` obsoleto (de la cola anterior) llega justo tras «Crear emisora» → NO debe desactivarla (test en T3).
- Fallo del primer lote → la cola actual no se toca (test en T3/T4).
- Station sin canciones reproducibles (`playable=false` en todas) → toast, sin cargar (test en T3).
- Item de Home/Recientes de tipo `stations` con `isLive=true` → se descarta (test en T5).

## Mapa de ficheros
- `crates/am-api/src/stations.rs` (nuevo): `Station`, `parse_station`, `parse_next_tracks`, métodos de `AppleMusicClient`.
- `crates/am-api/src/{lib.rs,recent.rs,home.rs}`: exportar; `RecentItem::Station`.
- `crates/library/src/lib.rs`: métodos de `MusicApi` y de `Library`.
- `crates/app/src/vm/station.rs` (nuevo): `StationRunner`.
- `crates/app/src/vm/{actions.rs,recent.rs}`, `crates/app/src/views/{actions.rs,ctx.rs,recent.rs,home.rs,library.rs,search.rs}`: UI y cableado.

---

### Task 1: `am-api` — stations

**Files:** Create `crates/am-api/src/stations.rs`, fixtures en `crates/am-api/tests/fixtures/` (`station_song.json`, `station_artist.json`, `next_tracks.json`, recortados del formato del findings); Modify `crates/am-api/src/lib.rs`; Test `crates/am-api/tests/stations.rs`.

**Interfaces:**
- Produces:
  - `pub struct Station { pub id: String, pub name: String, pub kind: String, pub is_live: bool, pub artwork: Option<Artwork> }` (`Debug, Clone, PartialEq, Serialize, Deserialize`), re-exportada en `lib.rs`.
  - `pub(crate) fn parse_station(v: &Value) -> Option<Station>` (solo `type == "stations"`).
  - `pub fn parse_next_tracks(page: &Value) -> Vec<Song>` (usa `models::parse_song` sobre `data[]` con `type == "songs"`).
  - `AppleMusicClient::station_of_song(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError>` → `GET {api}/catalog/{sf}/songs/{id}/station`.
  - `AppleMusicClient::station_of_artist(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError>` → `/artists/{id}/station`.
  - `AppleMusicClient::next_tracks(&self, station_id: &str) -> Result<Vec<Song>, ApiError>` → `POST {amp_base}/me/stations/next-tracks/{station_id}` con `post_json(&url, &json!({}))`.

- [ ] **Step 1:** Tests en `tests/stations.rs`: `parse_station` lee id/name/kind/isLive/artwork del fixture; descarta tipos distintos de `stations`; `parse_next_tracks` devuelve 2 canciones con `playable`; una página vacía da `vec![]`. Seguir el estilo de `tests/recent.rs`.
- [ ] **Step 2:** `cargo test -p am-api --test stations` → FALLA (no compila).
- [ ] **Step 3:** Implementar `stations.rs` con las firmas anteriores (reutilizar `get_json_optional` para 404/400 → `Ok(None)` en las dos `station_of_*`; el 400 de álbum no se llama nunca). Declarar `pub mod stations;` y `pub use stations::Station;`.
- [ ] **Step 4:** `cargo test -p am-api` → PASA; `cargo build --workspace`.
- [ ] **Step 5:** Commit `feat(am-api): stations (emisora de canción/artista y next-tracks)`.

### Task 2: `library` — acceso a stations

**Files:** Modify `crates/library/src/lib.rs`; Test `crates/library/tests/stations.rs`.

**Interfaces:**
- Consumes: T1.
- Produces: en `trait MusicApi` (con implementación por defecto para no romper fakes): `async fn station_of_song(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> { Ok(None) }`, `async fn station_of_artist(...)` ídem, `async fn next_tracks(&self, station_id: &str) -> Result<Vec<Song>, ApiError> { Ok(Vec::new()) }`; la impl para `AppleMusicClient` las delega. En `Library` (sin caché, acciones puntuales como `artist_by_name`): `pub async fn station_of_song(&self, id: &str)`, `pub async fn station_of_artist(&self, id: &str)` (usan `self.storefront`) y `pub async fn next_tracks(&self, station_id: &str)`.

- [ ] **Step 1:** Test con el fake de `tests/common` (ampliarlo si hace falta): `Library::next_tracks` devuelve lo del fake; `station_of_song` pasa el storefront correcto; sin implementar el fake, devuelve `None`/vacío.
- [ ] **Step 2:** `cargo test -p library --test stations` → FALLA.
- [ ] **Step 3:** Implementar. 
- [ ] **Step 4:** `cargo test -p library` y `cargo build --workspace` → PASAN.
- [ ] **Step 5:** Commit `feat(library): acceso a stations`.

### Task 3: `app` — `StationRunner` (lógica pura)

**Files:** Create `crates/app/src/vm/station.rs`; Modify `crates/app/src/vm/mod.rs` (`pub mod station;`); Test: módulo `#[cfg(test)]` en el mismo fichero y/o `crates/app/tests/station_vm.rs`.

**Interfaces:**
- Consumes: `am_api::Song`, `player::engine::{Command, Event}`, `vm::actions::playable_ids`.
- Produces (sin GTK ni red):
  ```rust
  pub const REFILL_THRESHOLD: usize = 3;
  pub struct StationRunner { /* estado privado */ }
  pub enum BatchOutcome { Load(Command), Enqueue(Command), Empty, Retry, Failed }
  impl StationRunner {
      pub fn new() -> Self;                       // sin emisora
      pub fn is_active(&self) -> bool;            // Starting o Active
      pub fn station_id(&self) -> Option<&str>;
      /// Registra una emisora nueva (estado Starting); descarta la anterior.
      pub fn begin(&mut self, station_id: &str);
      /// Lote recibido. `remaining` = canciones por delante de la actual en la cola, antes de añadir.
      /// Primer lote (estado Starting): `Load(Command::Load{queue,start:0})`. Después: `Enqueue(Command::Enqueue(ids))`.
      /// Sin canciones reproducibles nuevas → `Empty`. Error: primer fallo → `Retry`, segundo → `Failed` (y deja de estar en vuelo).
      pub fn on_batch(&mut self, res: Result<Vec<Song>, String>) -> BatchOutcome;
      /// Evento del motor; `remaining` calculado por el llamador. Devuelve `Some(station_id)` si hay que pedir un lote.
      pub fn on_event(&mut self, ev: &Event, remaining: usize) -> Option<String>;
      /// Tras `Enqueue`, ¿hace falta otro lote ya? (`remaining_after <= REFILL_THRESHOLD` y no en vuelo).
      pub fn want_more(&mut self, remaining_after: usize) -> Option<String>;
      pub fn deactivate(&mut self);
  }
  ```
- Reglas: guarda `fed` (ids ya cargados/encolados). `on_event(TrackChanged)` con `remaining <= 3` y sin petición en vuelo → pedir lote (marca en vuelo). `on_event(QueueChanged(q))`: en `Starting` se ignora hasta ver un `QueueChanged` que contenga algún id de `fed` (pasa a `Active`); en `Active`, si `q` está vacía o no comparte ningún id con `fed` → `deactivate()`. `Event::EndOfQueue` no desactiva. Filtrar de cada lote los ids ya en `fed`.

- [ ] **Step 1:** Tests (nombres exactos): `first_batch_loads_and_starts_station`, `refill_requested_when_remaining_at_or_below_threshold`, `no_refill_above_threshold_or_while_in_flight`, `later_batches_enqueue_without_duplicates`, `stale_queue_changed_before_load_does_not_deactivate`, `queue_replaced_by_unrelated_ids_deactivates`, `user_enqueue_keeps_station_active`, `error_retries_once_then_fails_and_allows_next_track_retry`, `batch_without_playable_songs_is_empty`, `want_more_after_enqueue_when_still_low`.
- [ ] **Step 2:** `cargo test -p app station` → FALLA.
- [ ] **Step 3:** Implementar `StationRunner` con las firmas y reglas anteriores (máquina de estados `Idle/Starting/Active` + `in_flight` + `retried`).
- [ ] **Step 4:** `cargo test -p app` → PASA.
- [ ] **Step 5:** Commit `feat(app): gestor de emisora (StationRunner)`.

### Task 4: «Crear emisora» en el menú y cableado en `UiCtx`

**Files:** Modify `crates/app/src/vm/actions.rs` (+tests), `crates/app/src/views/ctx.rs`, `crates/app/src/views/actions.rs`, `crates/app/src/views/search.rs` (artistas con menú), `crates/app/src/vm/player.rs` (si falta, método `remaining_after_current(&self) -> usize`).

**Interfaces:**
- Consumes: T2 (`Library::station_of_song/artist`, `next_tracks`), T3.
- Produces:
  - `Action::CreateStation` (nombre GIO `"create-station"`, etiqueta `tr("Crear emisora")`), añadida a `Action::ALL` al final y a `menu_items` para `Target::Song`, `Target::Album` y el nuevo `Target::Artist { id: String }`; no para playlists. `Target::Artist` solo ofrece `[CreateStation]`.
  - `pub fn station_source(t: &Target) -> Option<StationSource>` en `vm/actions.rs` con `pub enum StationSource { Song(String), Artist(String) }`: canción → `Song(play_id)`; álbum → `Song` de su primera canción reproducible (requiere resolver canciones: se hace en la vista con `resolve_songs`, así que para `Album` la función devuelve `None` y la vista resuelve); artista → `Artist(id)`.
  - `UiCtx::start_station(self: &Rc<Self>, station_id: String)`: crea/usa `StationRunner` (campo `RefCell<StationRunner>` en `UiCtx`), `begin`, pide el primer lote con `run_async` sobre `services.library.next_tracks`, y según `on_batch`: `Load(cmd)` → `engine.send(cmd)` + toast «Emisora iniciada»; `Empty` → toast `tr("La emisora no tiene canciones reproducibles")`; `Failed` → toast de error y `deactivate`. Un fallo del primer lote NO envía ningún comando al motor.
  - `UiCtx::create_station(self: &Rc<Self>, target: &Target)`: resuelve la station (canción/artista con `station_of_*`; álbum: primera canción reproducible vía `resolve_songs`, si no hay → toast) y llama a `start_station`. Sin station → toast `tr("No se encontró la emisora")`.
  - En `dispatch(ev)`: tras `self.player.apply(ev)`, si el runner está activo llamar `on_event(ev, remaining)`; si devuelve `Some(id)` pedir lote y aplicar `Enqueue`; tras encolar, `want_more(remaining_after)` por si sigue baja. Los ids nuevos se registran con `request_meta`.
- `views/actions.rs::run`: `Action::CreateStation => ctx.create_station(&target)`. Los demás `match` sobre `Action` se completan.

- [ ] **Step 1:** Tests en `vm/actions.rs`: `create_station_in_menu_for_song_album_artist_not_playlist`, `artist_target_menu_is_only_create_station`, `station_source_for_song_and_artist`, y actualizar el test `menu_has_five_entries…` y `names` para la entrada nueva (orden: …, `go-to-artist`, `create-station`).
- [ ] **Step 2:** `cargo test -p app actions` → FALLA.
- [ ] **Step 3:** Implementar `vm/actions.rs` (Action, Target::Artist, menu_items, station_source, textos de toast). Actualizar todos los `match` exhaustivos del workspace.
- [ ] **Step 4:** Implementar `UiCtx::{start_station, create_station}` y el enganche en `dispatch` y `run`; menú de artistas en `search.rs` (`Item::Artist` → `Some(Target::Artist{id})`). Ningún trabajo de red en el hilo de GTK (usar `run_async`).
- [ ] **Step 5:** `cargo test --workspace` y `cargo build --workspace` → PASAN. Comprobar a mano con `cargo run -p app` si hay entorno gráfico; si no, indicarlo.
- [ ] **Step 6:** Commit `feat(app): «Crear emisora» en el menú contextual`.

### Task 5: Stations en Home y Recientes

**Files:** Modify `crates/am-api/src/recent.rs`, `crates/am-api/src/home.rs` (si hace falta), `crates/app/src/vm/recent.rs`, `crates/app/src/vm/actions.rs`, `crates/app/src/views/{recent.rs,home.rs,library.rs,actions.rs}`; Tests `crates/am-api/tests/{recent.rs,home.rs}` + `vm/recent.rs`.

**Interfaces:**
- Consumes: T1 (`Station`, `parse_station`), T4 (`UiCtx::start_station`).
- Produces:
  - `RecentItem::Station(Station)` (nueva variante); `id()`/`artwork()` la cubren; `parse_recent_item` acepta `type == "stations"` y **descarta** `is_live == true`. Se actualiza el comentario de documentación («estaciones se descartan» ya no es cierto; solo las en directo).
  - `vm::recent::detail_ref(&RecentItem) -> Option<DetailRef>` (`None` para estaciones); los llamadores (`views/home.rs`, `views/recent.rs`) abren ficha solo con `Some`.
  - `Target::Station { id: String }` con menú `[Action::PlayStation]`: nueva acción GIO `"play-station"`, etiqueta `tr("Reproducir emisora")`, que llama a `ctx.start_station(id)`. Doble clic sobre una tarjeta de station → `start_station`. `card_texts` para estaciones: (nombre, `tr("Emisora")`).
- [ ] **Step 1:** Tests: `am-api` — fixture con station normal, station live y álbum mezclados → `parse_recent_page` mantiene la normal y el álbum y descarta la live; `parse_recommendations` conserva una sección que solo tiene stations. `app` — `card_texts`, `target` y `detail_ref` para `Station`; `menu_items(Target::Station) == [PlayStation]`.
- [ ] **Step 2:** `cargo test -p am-api -p app` → FALLA.
- [ ] **Step 3:** Implementar variante, parser, `vm/recent.rs`, `Target::Station`, `Action::PlayStation` y el doble clic en `card_factory` (`views/library.rs`) / `views/actions.rs::play_target`.
- [ ] **Step 4:** `cargo test --workspace`, `cargo build --workspace`; actualizar `docs/plans/2026-11-22-home-endpoints-findings.md` solo con una nota de que las stations ya no se omiten.
- [ ] **Step 5:** Commit `feat: stations visibles y reproducibles en Home y Recientes`.

### Task 6: Cierre — checklist manual y documentación

**Files:** Create `docs/plans/2026-12-02-stations-manual-checklist.md`; Modify `docs/plans/2026-12-02-stations-design.md` (estado: implementado).

- [ ] **Step 1:** Checklist manual (marcar «pendiente de prueba por el usuario»): crear emisora desde canción, artista y álbum; 30+ min sin que se acabe; lanzar otro álbum desactiva el relleno; añadir a la cola no la desactiva; doble clic en station de Home y de Recientes; sin red (toast y cola intacta); fallo del primer lote no toca la cola actual.
- [ ] **Step 2:** `cargo test --workspace` completo en verde; anotar el resultado.
- [ ] **Step 3:** Commit `docs: checklist manual y cierre de stations`.
