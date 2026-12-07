# Podcasts — plan de implementación

> **Para agentes:** SUB-SKILL OBLIGATORIA: superpowers:subagent-driven-development (o superpowers:executing-plans) tarea a tarea. Los pasos usan casillas (`- [ ]`).

**Objetivo:** sección «Podcasts» para buscar, suscribirse y escuchar episodios por streaming, con la
posición recordada y la continuación al siguiente no escuchado. Para ello, el motor aprende a
reproducir audio normal (MP3 o AAC sin cifrar) desde una URL.

**Arquitectura:** `TrackId` sigue siendo `String`. Los episodios son `ep:<id>`. Un `RouterSource`
despacha por prefijo entre `AppleSource` y una `PlainSource` nueva (HTTP con `Range` y symphonia), que
presenta el fichero como segmentos virtuales de 10 s. `InitInfo` lleva el códec y el worker crea el
decodificador adecuado. Los datos de podcasts viven en un SQLite propio (`podcasts.db`).

**Tecnología:** Rust, symphonia 0.5 (features `aac`, `mp3` e `isomp4`), reqwest 0.12 (rustls),
rusqlite 0.32 (bundled), quick-xml, sha2 0.10, GTK4, libadwaita y Relm4.

**Spec:** `docs/plans/2026-11-28-podcasts-design.md` (léela antes de empezar).

## Restricciones globales
- Todo en Rust; sin GStreamer ni webviews. Nuestro código sin el CDM ≤ 30 MiB de RSS.
- La ruta de Apple Music debe quedar funcionalmente idéntica: `cargo test -p player` y
  `cargo test --workspace` pasan al final de cada tarea.
- Los textos de la interfaz, en español y pasados por `tr()`, como en el resto de `crates/app`.
- Los datos de podcasts se guardan en `~/.local/share/atemusic/podcasts.db` (`data_dir()` de
  `runtime.rs`). **Nunca** se recrean ni se borran ante un esquema desconocido: se devuelve un error.
- El episodio entero nunca se carga en memoria. Las lecturas HTTP van en trozos de 256 KiB como máximo.
- Commits en español con el estilo del repo (`feat(player): …`, `feat(podcasts): …`, `feat(app): …`)
  y la línea `Co-Authored-By` que indique la sesión.
- Se trabaja en un worktree. Al fusionar, borrar `target/` del worktree y el propio worktree (regla del
  usuario: sin compilaciones antiguas).

## Foco de revisión
1. **Redirecciones y servidores sin `Range`:** los enlaces de los feeds pasan por rastreadores (302 →
   302 → CDN), y algunos servidores responden 200 con el fichero entero en lugar de 206. Aun así el
   episodio debe sonar, y el avance y retroceso deben funcionar. Tests en la Tarea 3.
2. **Feeds raros:** sin `guid`, sin `itunes:duration`, con duraciones «SSSS», «MM:SS» o «HH:MM:SS»,
   descripciones en HTML o CDATA, items sin `enclosure` y fechas no parseables. Ninguno debe romper el
   parseo. Tests en la Tarea 4.
3. **Retomar a mitad de episodio** en un MP3 sin índice: debe sonar a ±2 s de la posición guardada.
   Tests en la Tarea 3 (segmento fuera de orden) y en la Tarea 2 (`LoadAt`).
4. **Cerrar la app con un episodio sonando:** la posición se guarda. Test en la Tarea 6.
5. **Episodios de 2–3 h:** ninguna petición pide más de 256 KiB (salvo el servidor sin `Range`, que se
   lee en flujo). Test en la Tarea 3.

---

### Task 1: Códec en `InitInfo` y decodificador MP3

**Ficheros:**
- Modificar: `crates/player/Cargo.toml` (symphonia: `features = ["aac", "mp3"]`)
- Modificar: `crates/player/src/decode.rs`, `crates/player/src/fmp4.rs`, `crates/player/src/engine/worker.rs:185-230`
- Modificar: `crates/player/src/test_support.rs`
- Tests: `crates/player/tests/decode.rs`, `crates/player/tests/engine.rs`

**Interfaces:**
- Produce:
  - `pub enum Codec { Aac, Mp3 }` (en `decode.rs`; `Debug, Clone, Copy, PartialEq, Eq`).
  - `InitInfo.codec: Codec`. `fmp4::parse_init` pone `Codec::Aac`.
  - `InitInfo::plain(codec: Codec, asc: Vec<u8>, sample_rate: u32, channels: u16) -> InitInfo`, con
    `scheme: Scheme::None`, `timescale = movie_timescale = sample_rate`, `edit: None` y el resto vacío o 0.
  - `pub struct AudioDecoder` con `new(codec: Codec, asc: &[u8], sample_rate: u32, channels: u16) -> Result<AudioDecoder, DecodeError>`,
    `decode(&mut self, frame: &[u8]) -> Result<Vec<f32>, DecodeError>`, `sample_rate()` y `channels()`.
    En AAC delega en `AacDecoder`, que no cambia: la comprobación de ID_END sigue siendo solo para AAC.
  - `pub fn asc_for_lc(sample_rate: u32, channels: u16) -> Option<[u8; 2]>`, el ASC de AAC-LC
    (object type 2) para fuentes ADTS sin extradata. `None` si la frecuencia no está en `SAMPLE_RATES`.
  - `test_support::silent_mp3(frames: usize) -> Vec<u8>`: frames MPEG-1 Layer III de 128 kbps,
    44,1 kHz y estéreo; cabecera `FF FB 90 00` seguida de 413 bytes a cero (417 por frame, 1152
    muestras por frame).
- El worker usa `AudioDecoder::new(init.codec, &init.audio_specific_config, init.sample_rate, init.channels)`.

- [ ] **Paso 1: tests que fallan.** En `tests/decode.rs`:
  - `asc_for_lc_matches_adts_fixture`: `asc_for_lc(44100, 2) == Some(asc_from_adts(&sine440[..7]))`.
    Además, `asc_for_lc(12345, 2) == None`.
  - `decodes_silent_mp3`: separa `silent_mp3(10)` en frames de 417 bytes y los decodifica con
    `AudioDecoder::new(Codec::Mp3, &[], 44100, 2)`. Comprueba `sample_rate() == 44100`,
    `channels() == 2`, un total de muestras por canal entre 9·1152 y 10·1152 (el primero puede salir
    vacío) y que todas son `abs() < 1e-3`.
  - `audio_decoder_aac_equals_aac_decoder`: el mismo PCM que `AacDecoder` con `sine440.aac`.

  En `tests/engine.rs`, `plays_mp3_track`: un fake de fuente (el patrón de los fakes existentes) devuelve
  un `PreparedTrack` con `InitInfo::plain(Codec::Mp3, vec![], 44100, 2)`, 3 segmentos de 10 frames MP3
  silenciosos y `start_time: None`. Comprueba que llega `TrackChanged` y luego `EndOfQueue`, y que el
  sink de test recibe ≥ 25·1152 frames.
- [ ] **Paso 2:** `cargo test -p player --features test-support` → FALLAN (no compilan).
- [ ] **Paso 3:** implementar las interfaces de arriba.
- [ ] **Paso 4:** `cargo test -p player --features test-support` → todo PASA, también los tests previos
  (gapless, hls y engine).
- [ ] **Paso 5:** commit `feat(player): códec en InitInfo y decodificación MP3`.

### Task 2: `Command::LoadAt` y `RouterSource`

**Ficheros:**
- Modificar: `crates/player/src/engine/mod.rs`, `crates/player/src/engine/worker.rs`
- Crear: `crates/player/src/router.rs` (+ `pub mod router;` en `lib.rs`)
- Tests: `crates/player/tests/engine.rs`, `crates/player/tests/router.rs`

**Interfaces:**
- Produce:
  - `Command::LoadAt { queue: Vec<TrackId>, start: usize, position: Duration }`: como `Load`, pero el
    primer slot arranca en `position` (el `start_at` del `Slot`, la misma vía que el seek). No emite
    `Seeked`. Si `position >= duration`, se comporta como hoy un arranque más allá del final.
  - `pub struct RouterSource` con `new(default: Arc<dyn TrackSource>) -> Self` y
    `route(self, prefix: &'static str, source: Arc<dyn TrackSource>) -> Self`. Implementa
    `TrackSource`. `prepare`, `segment`, `segment_timed` y `release` despachan por
    `id.starts_with(prefix)` (en `release` y `segment*`, con `track.id`). Lo que no coincide va a
    `default`.
- Si algún `match` exhaustivo sobre `Command` fuera del motor deja de compilar (spike-cli, app),
  añade el brazo nuevo.

- [ ] **Paso 1: tests que fallan.**
  - `load_at_starts_at_position` (engine): una pista fake de 30 s (patrón existente). Con
    `LoadAt { start: 0, position: 12s }`, el primer `Event::Position` tras `TrackChanged` está en
    `[12 s, 13 s)`, y no llega ningún `Seeked`.
  - `router_dispatches_by_prefix` (router): dos fakes que registran qué ids reciben. Prepara `"123"` y
    `"ep:abc"`, pide el segmento 0 de cada uno y libéralos. `"ep:abc"` solo llega al fake de la ruta y
    `"123"` solo al de por defecto.
- [ ] **Paso 2:** `cargo test -p player --features test-support load_at router` → FALLAN.
- [ ] **Paso 3:** implementar.
- [ ] **Paso 4:** `cargo test --workspace` → PASA.
- [ ] **Paso 5:** commit `feat(player): LoadAt con posición inicial y RouterSource por prefijo`.

### Task 3: Crate `http-source` (`PlainSource`)

**Ficheros:**
- Crear: `crates/http-source/{Cargo.toml, src/lib.rs, src/range.rs, src/plain.rs}`
- Tests: `crates/http-source/tests/plain_source.rs`, `crates/http-source/tests/support/mod.rs`
  (servidor HTTP mínimo sobre `tokio::net::TcpListener`)

**Interfaces:**
- Consume: `player::source::*`, `player::fmp4::InitInfo::plain`, `player::decode::{Codec, asc_for_lc}` (Tarea 1).
- Produce:
  - `pub struct ResolvedAudio { pub url: String, pub duration_hint: Option<Duration> }`
  - `pub trait UrlResolver: Send + Sync { fn resolve(&self, id: &str) -> Option<ResolvedAudio>; }`
  - `pub struct PlainSource` con `new(http: reqwest::Client, resolver: Arc<dyn UrlResolver>, rt: tokio::runtime::Handle) -> Self`.
    Implementa `TrackSource`.
  - `pub const SEGMENT: Duration = Duration::from_secs(10);` y `pub const CHUNK: u64 = 256 * 1024;`
- **`range.rs` — `RangeReader`:** implementa `Read + Seek + symphonia::core::io::MediaSource`.
  Se usa dentro de `spawn_blocking` y hace las peticiones con `rt.block_on`. Pide `Range: bytes=a-b`
  de `CHUNK` como máximo. La primera respuesta fija la URL final (tras las redirecciones de reqwest) y
  la longitud (`Content-Range` o `Content-Length`). Si el servidor responde 200 a un `Range`, pasa a
  modo flujo: seek hacia delante = leer y descartar; hacia atrás = nueva petición desde 0. Los errores
  de E/S llevan dentro `HttpError::Status(u16)` o `HttpError::Net(String)`
  (`io::Error::other`), que `plain.rs` convierte: 404/410 → `Unavailable`, resto → `Network`.
- **`plain.rs`:**
  - `prepare`: resuelve (sin resultado → `Unavailable`) y sondea con symphonia, con la pista de la
    extensión de la URL. El códec es AAC (con el ASC de `extra_data`, o `asc_for_lc` si falta) o MP3;
    cualquier otro → `Format`. La duración sale de `n_frames / sample_rate`, si no de `duration_hint`, y
    si no hay ninguna → `Format("duración desconocida")`. `segment_durations` son trozos de `SEGMENT`,
    con el resto en el último. El `handle` guarda el `FormatReader` tras un `Mutex`, el siguiente índice
    esperado y un paquete pendiente.
  - `segment_timed(i)`: si `i` no es el esperado, hace `seek(SeekMode::Coarse, Time(i·10 s))` y
    descarta el pendiente. Lee paquetes de la pista hasta que su `ts` llega a `(i+1)·10 s`; ese paquete
    se guarda como pendiente. El último segmento lee hasta el EOF. `start_time` es el `ts` del primer
    paquete en muestras (timescale = sample_rate).

- [ ] **Paso 1: servidor de test** (`support/mod.rs`): `serve(routes) -> SocketAddr`, con rutas
  `bytes` (con `Range` → 206), `bytes_no_range` (siempre 200 con todo), `redirect -> path` (302) y
  404 para lo demás. Registra la longitud de cada rango pedido.
- [ ] **Paso 2: tests que fallan.** El fixture es `include_bytes!("../../player/tests/fixtures/sine440.aac")` repetido 30 veces (unos 30 s de ADTS). `silent_mp3` viene de `player::test_support`: dev-dependency `player = { path = "../player", features = ["test-support"] }`.
  El resolvedor de test mapea ids a URLs.
  - `prepares_adts_aac`: duración entre 29,8 y 30,2 s, 3 segmentos, `init.codec == Codec::Aac`,
    44100 Hz y 2 canales.
  - `segments_in_order_cover_stream`: la suma de frames de los segmentos 0..3 está a ±2 frames de
    `30·44100/1024`; `start_time` del segmento 1 a ±1024 de 441000.
  - `segment_out_of_order_seeks`: pedir directamente el segmento 2 da un `start_time` a ±2 s
    (en muestras) de 882000.
  - `prepares_silent_mp3`: `silent_mp3(1000)` da `Codec::Mp3` y una duración a ±0,1 s de 26,12 s.
  - `follows_redirects`: dos 302 encadenados hasta `bytes`; prepara y lee el segmento 0.
  - `server_without_range_still_plays`: `bytes_no_range`; los segmentos 0, 2 y luego 1 (atrás) se
    leen sin error.
  - `range_requests_are_bounded`: tras leer todo, ningún rango registrado supera `CHUNK`.
  - `not_found_is_unavailable` y `unknown_id_is_unavailable`: `SourceError::Unavailable`.
- [ ] **Paso 3:** `cargo test -p http-source` → FALLAN.
- [ ] **Paso 4:** implementar.
- [ ] **Paso 5:** `cargo test -p http-source && cargo test --workspace` → PASA.
- [ ] **Paso 6:** commit `feat(http-source): PlainSource con lectura por rangos y segmentos virtuales`.

### Task 4: Crate `podcasts`: modelo, feed, almacén y reglas

**Ficheros:**
- Crear: `crates/podcasts/{Cargo.toml, src/lib.rs, src/model.rs, src/feed.rs, src/store.rs, src/rules.rs}`
- Fixtures: `crates/podcasts/tests/fixtures/{normal.xml, raro.xml}`
- Tests: `crates/podcasts/tests/{feed.rs, store.rs, rules.rs}`

**Interfaces:**
- Produce (`model.rs`):
  - `pub const TRACK_PREFIX: &str = "ep:";`
  - `Show { id, feed_url, title, author, description, artwork_url: Option<String>, subscribed: bool, updated_at: i64 }`
  - `Episode { id, show_id, guid: Option<String>, title, published_at: i64, duration: Option<Duration>, audio_url, mime: Option<String>, artwork_url: Option<String>, description }`
  - `Progress { position: Duration, played: bool }` (`Default`)
  - `show_id(feed_url: &str) -> String` y `episode_id(show_id: &str, guid: Option<&str>, audio_url: &str) -> String`:
    los 16 primeros caracteres hex de sha256 de `feed_url`, y de `show_id + "\n" + (guid o audio_url)`.
  - `track_id(episode_id) -> String` (`"ep:" + id`) y `episode_of(track_id) -> Option<&str>`.
- `feed.rs`:
  - `parse_feed(xml: &[u8], feed_url: &str) -> Result<ParsedFeed, FeedError>`, con
    `ParsedFeed { show: Show, episodes: Vec<Episode> }` y los episodios del más nuevo al más antiguo.
    Si una fecha no se puede parsear, se usa `0` y el orden del feed se conserva entre los empatados.
  - `parse_duration(s: &str) -> Option<Duration>` para «SSSS», «MM:SS» y «HH:MM:SS».
  - `strip_html(s: &str) -> String`: quita las etiquetas, decodifica las entidades básicas y colapsa
    los espacios.
  - Los items sin `enclosure url` se ignoran. La carátula del show sale de `itunes:image@href` y, si no,
    de `image/url`.
- `store.rs`:
  - `Store::open(path: &Path) -> Result<Store, StoreError>` y `Store::open_in_memory()`. Es
    `Send + Sync` (`Mutex<Connection>`). Esquema con `user_version = 1`. Una versión mayor →
    `StoreError::UnknownSchema`, y **sin borrar nada**.
  - `upsert_feed(&ParsedFeed) -> Result<()>`: conserva `subscribed` y no toca `progress`. Borra los
    episodios que ya no están en el feed; su progreso se queda, por si reaparecen.
  - `set_subscribed(show_id, bool)`, `subscribed_shows() -> Vec<Show>` (por título), `show(id)`,
    `episodes(show_id) -> Vec<Episode>` (del más nuevo al más antiguo), `episode(id)`.
  - `progress(episode_id) -> Progress`, `save_position(episode_id, pos: Duration, duration: Option<Duration>)`
    (aplica `is_played_at`; una vez escuchado, sigue escuchado aunque la posición baje) y
    `set_played(episode_id, played: bool)` (`false` → posición 0). Al darse de baja, el progreso se conserva.
- `rules.rs`:
  - `is_played_at(pos, duration) -> bool`: `pos ≥ 95 % de duration` **o** `duration − pos < 60 s`.
  - `resume_position(&Progress) -> Duration`: 0 si está escuchado; si no, la posición.
  - `enum Filter { All, Unplayed }` y `visible<'a>(eps: &'a [Episode], f: Filter, p: impl Fn(&str) -> Progress) -> Vec<&'a Episode>`.
  - `queue_from(eps: &[Episode], clicked: &str, p: impl Fn(&str) -> Progress) -> Vec<String>`: track
    ids de `clicked` y de los **no escuchados** que hay debajo en la lista (más antiguos), en orden.

- [ ] **Paso 1: fixtures.** `normal.xml`: 3 items con guid, fecha RFC 2822, duración «HH:MM:SS» y la
  carátula del show. `raro.xml`: un item sin guid, uno sin duración, uno con «MM:SS», uno con «3600»,
  uno sin `enclosure`, uno con fecha basura, descripción con CDATA y HTML.
- [ ] **Paso 2: tests que fallan.**
  - feed: `parses_normal_feed` (3 episodios, orden por fecha descendente, título, autor y carátula);
    `parses_odd_feed` (5 episodios; las duraciones `None`, 5 min 30 s o 1 h según el caso; el de fecha
    basura tiene `published_at == 0`; la descripción sin etiquetas); `episode_id_falls_back_to_url`
    (sin guid, el id es estable entre dos parseos); `parse_duration_formats`.
  - store: `upsert_keeps_subscription_and_progress` (suscribir, guardar la posición, hacer upsert de
    nuevo → se conservan ambos); `upsert_removes_missing_episodes`; `unknown_schema_is_error_not_wipe`
    (pon `user_version = 99` en un fichero temporal con una tabla; `open` falla y la tabla sigue ahí);
    `save_position_marks_played_near_end` (60 min: 56 min → escuchado; 30 min → no);
    `set_played_false_resets_position`.
  - rules: `is_played_thresholds` (100 min: 95 → sí, 94 → no; 10 min: 9 min 1 s → sí);
    `queue_skips_played_below` (con [e1, e2 escuchado, e3, e4], `queue_from(_, "e1")` da
    `["ep:e1", "ep:e3", "ep:e4"]`, y `queue_from(_, "e4")` da `["ep:e4"]`); `queue_includes_clicked_even_if_played`;
    `unplayed_filter`; `resume_played_is_zero`.
- [ ] **Paso 3:** `cargo test -p podcasts` → FALLAN.
- [ ] **Paso 4:** implementar.
- [ ] **Paso 5:** `cargo test -p podcasts` → PASA.
- [ ] **Paso 6:** commit `feat(podcasts): modelo, parseo de feeds, almacén SQLite y reglas de escucha`.

### Task 5: `podcasts`: búsqueda, refresco y resolvedor

**Ficheros:**
- Crear: `crates/podcasts/src/{search.rs, service.rs}`
- Tests: `crates/podcasts/tests/{search.rs, service.rs}` (con un servidor de test como el de la Tarea 3,
  copiado en `tests/support/mod.rs`)

**Interfaces:**
- Consume: `Store`, `parse_feed` (Tarea 4) y `http_source::{UrlResolver, ResolvedAudio}` (Tarea 3).
- Produce:
  - `SearchHit { collection_id: u64, title: String, author: String, artwork_url: Option<String>, feed_url: String }`
  - `parse_search(json: &[u8]) -> Result<Vec<SearchHit>, NetError>`: ignora los resultados sin
    `feedUrl` y usa `artworkUrl600`, o `artworkUrl100` si falta.
  - `Podcasts::new(store: Arc<Store>, http: reqwest::Client) -> Self` y
    `Podcasts::with_search_base(self, base: String) -> Self` (por defecto `https://itunes.apple.com`, para los tests).
  - `async fn search(&self, term: &str, country: &str) -> Result<Vec<SearchHit>, NetError>`, sobre
    `GET {base}/search?media=podcast&entity=podcast&limit=30&term=…&country=…`.
  - `async fn refresh(&self, feed_url: &str) -> Result<Show, NetError>`: descarga, parsea y hace upsert.
  - `async fn subscribe(&self, hit: &SearchHit) -> Result<Show, NetError>`: refresca y suscribe. Si
    el feed no trae carátula, usa la de `hit`.
  - `async fn refresh_stale(&self, max_age: Duration)`: refresca los suscritos con
    `updated_at` más antiguo que `max_age`, sin propagar los errores.
  - `pub fn store(&self) -> &Arc<Store>`
  - `impl UrlResolver for Store`: para `ep:<id>` devuelve `audio_url` y `duration`. Cualquier otro
    id → `None`.

- [ ] **Paso 1: tests que fallan.** `parse_search_skips_missing_feed` (un JSON fixture con 3
  resultados, uno sin `feedUrl` → 2); `search_hits_local_server`; `subscribe_stores_show_and_episodes`
  (sirve `normal.xml` → `subscribed_shows().len() == 1` y 3 episodios); `refresh_failure_keeps_data`
  (un 500 en el segundo refresco → `Err` y los episodios siguen); `resolver_maps_episode` y
  `resolver_ignores_apple_ids`.
- [ ] **Paso 2:** `cargo test -p podcasts` → FALLAN.
- [ ] **Paso 3:** implementar.
- [ ] **Paso 4:** `cargo test -p podcasts` → PASA.
- [ ] **Paso 5:** commit `feat(podcasts): búsqueda en el directorio de Apple, refresco y resolvedor`.

### Task 6: Cableado en la app: fuente, metadatos, MPRIS y progreso

**Ficheros:**
- Modificar: `crates/app/Cargo.toml`, `crates/app/src/runtime.rs` (`Services` y `bootstrap`)
- Modificar: `crates/app/src/views/ctx.rs:58-80` (`request_meta`) y `crates/app/src/views/player_bar.rs:481` (MPRIS)
- Crear: `crates/app/src/vm/podcast_meta.rs`, `crates/app/src/vm/progress.rs`
- Modificar: `crates/app/src/app.rs` (guardar la posición al cerrar, antes de `shutdown_shared`)
- Tests: `crates/app/tests/podcast_vm.rs`

**Interfaces:**
- Consume: `RouterSource` y `Command::LoadAt` (Tarea 2), `PlainSource` (Tarea 3), y `Podcasts` y `Store` (Tareas 4–5).
- Produce:
  - `Services.podcasts: Arc<podcasts::Podcasts>`. El almacén está en `data_dir(&home).join("podcasts.db")`.
    El motor recibe `RouterSource::new(apple).route(podcasts::TRACK_PREFIX, plain)`.
  - `vm::podcast_meta::episode_meta(store: &Store, ids: &[String]) -> HashMap<String, library::TrackMeta>`
    para los ids `ep:`: título del episodio, `artist` y `album` = título del show, duración, y como
    `artwork` un `Artwork { url: carátula del episodio, o si no la del show, width: 0, height: 0 }`.
    `request_meta` separa los `ep:` y los resuelve con esto (en `rt`, porque SQLite es bloqueante); el
    resto va a `library` como hoy.
  - MPRIS: un `CompositeMeta` en `crates/app` implementa `mpris::MetadataSource`. Para los ids `ep:`
    devuelve `TrackInfo` con `art_url` = la URL http de la carátula; los demás los delega en `LibraryMeta`.
  - `vm::progress::ProgressTracker` (lógica pura) con
    `on_event(&mut self, ev: &Event, now: Instant) -> Vec<Save>`, `on_shutdown(&self) -> Option<Save>`
    y `Save { episode_id: String, position: Duration, duration: Option<Duration> }`. Guarda cada ≥ 10 s
    de `Position`, al pasar a `Paused` y en `TrackChanged`/`EndOfQueue` (la última posición del
    anterior; si acabó solo, la posición es su duración). Ignora los ids que no son `ep:`. La app aplica
    cada `Save` con `store.save_position` en `rt`.
  - `ctx.play_episode(show_id: &str, episode_id: &str)`: `queue_from` con el progreso del almacén →
    `Command::LoadAt { queue, start: 0, position: resume_position(progress(episode_id)) }`.

- [ ] **Paso 1: tests que fallan** (`tests/podcast_vm.rs`, con `Store::open_in_memory`):
  `episode_meta_uses_show_title_and_art_fallback`; `tracker_saves_every_10s`;
  `tracker_saves_on_pause`; `tracker_marks_previous_on_track_change` (el `Save` del anterior lleva su
  duración cuando acabó); `tracker_ignores_apple_ids`; `tracker_shutdown_returns_current`.
- [ ] **Paso 2:** `cargo test -p app --test podcast_vm` → FALLAN.
- [ ] **Paso 3:** implementar y cablear (runtime, ctx, MPRIS y cierre).
- [ ] **Paso 4:** `cargo test --workspace` → PASA. `cargo build -p app` sin warnings nuevos.
- [ ] **Paso 5:** commit `feat(app): episodios en el motor, metadatos, MPRIS y progreso de escucha`.

### Task 7: Página Podcasts: barra lateral, búsqueda y suscritos

**Ficheros:**
- Modificar: `crates/app/src/views/sidebar.rs` (`ID_PODCASTS`, sección nueva) y `crates/app/src/views/mod.rs`
- Crear: `crates/app/src/views/podcasts.rs`, `crates/app/src/vm/podcasts.rs`
- Tests: `crates/app/tests/podcast_vm.rs` (añadir)

**Interfaces:**
- Consume: `Services.podcasts` (Tarea 6).
- Produce:
  - `pub const ID_PODCASTS: &str = "podcasts";`. Nueva `Section { title: "Podcasts", dynamic: false, entries: &[e(ID_PODCASTS, "Podcasts", "audio-input-microphone-symbolic", true)] }`
    justo después de «Library» (`SECTIONS` pasa a tener 5). No se toca la entrada oculta `ID_RADIO`.
  - La página registrada como `pages.register(ID_PODCASTS, &tr("Podcasts"), …)` tiene un `gtk::SearchEntry`
    arriba y una rejilla de tarjetas debajo, con el estilo de `recent.rs`. Con el campo vacío muestra
    los suscritos; al escribir (con un debounce de 300 ms) muestra los resultados de `search`, y al
    vaciarlo vuelven los suscritos. Al mostrarse por primera vez, `refresh_stale(6 h)`.
  - `vm::podcasts::Grid` (lógica pura): `enum GridMode { Subscribed, Results }` y
    `mode_for(query: &str) -> GridMode` (los espacios no cuentan). Los textos: sin suscripciones,
    «Busca un podcast para suscribirte»; sin resultados, «Sin resultados».
  - Al pulsar una tarjeta se llama a `podcast_detail::open(ctx, ShowRef)`. Esa función la crea la
    Tarea 8; aquí se deja un stub (sin `todo!()`) que abre una `adw::NavigationPage` vacía con el título.
    `enum ShowRef { Stored(String /*show_id*/), Hit(SearchHit) }`.
- [ ] **Paso 1: tests que fallan:** `mode_for_trims_spaces`, y que `sidebar::SECTIONS[2].entries[0].id == ID_PODCASTS`.
- [ ] **Paso 2:** `cargo test -p app` → FALLAN.
- [ ] **Paso 3:** implementar.
- [ ] **Paso 4:** `cargo test --workspace` → PASA. Comprobación visual por Broadway
  (`gtk4-broadwayd :5`, `GDK_BACKEND=broadway BROADWAY_DISPLAY=:5 target/debug/atemusic`,
  http://localhost:8085): aparece la entrada «Podcasts» y una búsqueda («la ruina») muestra tarjetas.
- [ ] **Paso 5:** commit `feat(app): página Podcasts con búsqueda y programas suscritos`.

### Task 8: Ficha del programa y episodios

**Ficheros:**
- Crear: `crates/app/src/views/podcast_detail.rs` (sustituye el stub de la Tarea 7) y `crates/app/src/vm/podcast_detail.rs`
- Tests: `crates/app/tests/podcast_vm.rs` (añadir)

**Interfaces:**
- Consume: `Store`, `rules::{visible, Filter, resume_position}`, `Podcasts::{refresh, subscribe}`,
  `ctx.play_episode` y `ShowRef`.
- Produce:
  - `vm::podcast_detail::episode_row(ep: &Episode, p: &Progress, today: (i32 /*año*/, u32, u32)) -> EpisodeRow`
    con `EpisodeRow { date: String, title: String, right: String, dimmed: bool }`:
    - `date`: «27 nov» si es del año en curso, «27 nov 2025» si no, y «» si `published_at == 0`.
      Meses: ene feb mar abr may jun jul ago sep oct nov dic.
    - `right`: si está empezado y no escuchado, «quedan N min» (redondeando hacia arriba, mínimo 1).
      Si no, la duración: «58 min» por debajo de 1 h y «1 h 04» desde 1 h. Sin duración, «».
    - `dimmed = p.played`.
  - La vista es una cabecera como la de `detail.rs` (carátula, título, autor, descripción plegable,
    botón «Suscribirse» / «Suscrito ✓»). Debajo, dos `ToggleButton` enlazados, «Todos» y
    «No escuchados» (este por defecto), y la lista de episodios. Al pulsar una fila,
    `ctx.play_episode`. Menú contextual: «Reproducir» y «Marcar como escuchado» o «Marcar como no
    escuchado». Al abrirse, muestra lo guardado y lanza `refresh` (con `ShowRef::Hit`, primero
    `refresh` y luego se pinta). El botón de suscripción llama a `subscribe` o a `set_subscribed(false)`.
  - Las filas se repintan con los `Save` de progreso (Tarea 6) para que «quedan N min» se actualice.
- [ ] **Paso 1: tests que fallan:** `row_date_same_and_other_year`, `row_right_duration_formats`
  (58 min; 1 h 04; sin duración), `row_remaining_rounds_up` (quedan 61 s → «quedan 2 min»),
  `row_played_is_dimmed_and_shows_duration`.
- [ ] **Paso 2:** `cargo test -p app` → FALLAN.
- [ ] **Paso 3:** implementar.
- [ ] **Paso 4:** `cargo test --workspace` → PASA. Por Broadway: abrir un programa, ver el filtro y
  la lista, y que pulsar un episodio lo pone en la barra de reproducción.
- [ ] **Paso 5:** commit `feat(app): ficha del programa con episodios, filtro y menú de escuchado`.

### Task 9: Pruebas manuales y paquete

**Ficheros:**
- Crear: `docs/plans/2026-11-28-podcasts-manual-checklist.md`

- [ ] **Paso 1:** escribir la lista de comprobación para el usuario: buscar y suscribirse; escuchar
  un episodio de un programa que use rastreadores (p. ej. de iVoox o Podtrac); avanzar y retroceder;
  pausar, cerrar la app, reabrirla y retomar; terminar un episodio y que siga el siguiente no
  escuchado; marcar como escuchado o no escuchado a mano; controles de GNOME con un episodio; volver a
  la música y que suene igual que antes; RAM reproduciendo un episodio (`--measure 600`).
- [ ] **Paso 2:** regenerar el paquete (`packaging/make-dist.sh`) e instalarlo (`install.sh`) para
  que el usuario pruebe con el binario instalado.
- [ ] **Paso 3:** commit `docs: lista de pruebas manuales de podcasts`.
