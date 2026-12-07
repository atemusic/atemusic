# Radios online — plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** escuchar radios online (radio-browser.info y por URL) con favoritas, en la misma barra que la música y los podcasts, y que el buscador general encuentre también podcasts y radios.

**Architecture:** el motor (`crates/player`) aprende pistas **en directo** (`PreparedTrack.live`): segmentos sin fin, sin seek ni precarga, y un evento `StreamTitle` que viaja en los segmentos. Una fuente nueva `LiveSource` (`crates/http-source`) resuelve `.pls`/`.m3u`, lee el stream con ICY y demultiplexa MP3/ADTS-AAC con symphonia. El crate nuevo `crates/radio` guarda las emisoras (`radios.db`) y busca en radio-browser. La app enruta `radio:` con `RouterSource`, añade la página Radio y amplía el buscador general.

**Tech Stack:** Rust, GTK4/libadwaita/Relm4, symphonia 0.5 (mp3, aac), reqwest 0.12, rusqlite, serde_json, sha2.

**Spec:** `docs/plans/2026-11-29-radio-design.md`

## Global Constraints
- Todo en Rust; RAM de nuestro código sin el CDM ≤ 30 MiB. En directo el uso de memoria se mantiene plano: como mucho 2–3 segmentos en vuelo y contrapresión sobre la lectura HTTP.
- Apple Music y podcasts se comportan igual: `cargo test --workspace` pasa (`am-auth login_times_out` y `library ten_thousand_songs_store_and_read_fast` son intermitentes bajo carga: repetir solos).
- Textos de UI en español con `tr()`. Avisos de error concretos; «Sin conexión» solo para fallos reales de red.
- `radios.db` vive en `data_dir()` y **nunca** se borra ni se recrea (`UnknownSchema` → se avisa y se usa un almacén en memoria, como `podcasts.db`).
- Ids de pista `radio:<id>`; `id` = `stationuuid` de radio-browser o 16 hex de sha256 de la URL para las añadidas a mano.
- Fuera de v1: HLS (`.m3u8`, `application/vnd.apple.mpegurl`, `application/x-mpegurl`), Opus y Ogg → `SourceError::Format("formato no soportado")`, que la app muestra como «Formato no soportado».
- radio-browser: User-Agent `atemusic/0.1`, sin datos del usuario; base `https://all.api.radio-browser.info`.
- Pulsar una emisora sustituye la cola por esa emisora sola.
- Pruebas sin red real: servidor HTTP local como `crates/http-source/tests/support/mod.rs`.
- Commits en español con `Co-Authored-By`. Trabajo en el worktree `feat/radio`; al fusionar se borra su `target/`.

## Review Focus
1. **Emisora sin `icy-metaint`** (no manda títulos): suena igual, y el título es el nombre de la emisora. → test `live_without_icy_plays` (Tarea 3).
2. **El servidor corta a mitad o termina el stream:** se reconecta hasta 3 veces y después falla con `Network`; nunca se cuelga. → test `live_reconnects_after_drop` y `live_gives_up_after_retries` (Tarea 3).
3. **Pausa larga y reanudar:** vuelve al directo reabriendo la conexión, sin reproducir lo viejo. → test `live_resume_reprepares` (Tarea 1).
4. **Títulos ICY en Latin-1:** muchos servidores no usan UTF-8. Se decodifica UTF-8 y, si no es válido, Latin-1. → test `icy_title_latin1_fallback` (Tarea 2).
5. **URL que no es audio** (una página HTML, un `.m3u8`) al añadir por URL: aviso claro y no se guarda. → test `add_by_url_rejects_html_and_hls` (Tarea 5).

---

### Task 1: Motor: pistas en directo y título del stream

**Files:**
- Modify: `crates/player/src/source.rs` (`PreparedTrack.live`, `SegmentData.title`)
- Modify: `crates/player/src/engine/mod.rs` (`Event`, `EngineSnapshot`), `crates/player/src/engine/worker.rs`
- Modify: todos los constructores de `PreparedTrack`/`SegmentData` (`crates/apple-source`, `crates/http-source/src/plain.rs`, `crates/player/tests/support/fakes.rs`, …) con `live: false` / `title: None`
- Modify: consumidores de `Event::TrackChanged` (`crates/app`, `crates/mpris`): solo lo justo para compilar
- Test: `crates/player/tests/engine.rs`

**Interfaces:**
- Produces:
  - `PreparedTrack { …, pub live: bool }`. Con `live`, `duration` es `Duration::ZERO` y `segment_durations` lleva un único valor que es la duración nominal de cada segmento.
  - `SegmentData { frames, start_time, pub title: Option<String> }`: es `Some` solo cuando el título cambió en ese segmento.
  - `Event::TrackChanged { index, id, duration, live: bool }` y `Event::StreamTitle { id: TrackId, title: String }`. Este último se emite al **consumir** (decodificar) el segmento que lo trae, no al pedirlo.
  - `EngineSnapshot.live: bool`.
- Comportamiento en directo:
  - Se piden segmentos `0, 1, 2…` sin límite, y como mucho 2 por delante del que se consume. Esa regla ya existe; con ella la fuente no lee de la red más de lo pedido.
  - `Command::Seek` se ignora y no emite `Seeked`. No hay precarga de la siguiente pista.
  - `Command::Play`/`TogglePause` sobre una pista en directo pausada **recarga** la pista actual con un `release` y un `prepare` nuevo, empezando por el segmento 0.
  - Si un segmento falla de forma no reintentable, o se agotan los reintentos, la pista falla como hoy y se pasa a la siguiente o se para.

- [ ] **Step 1: tests que fallan** en `tests/engine.rs`, con un fake que devuelva `live: true` y segmentos sin fin:
  - `live_track_plays_beyond_segment_durations`: con `segment_durations.len() == 1` se consumen ≥ 5 segmentos.
  - `live_seek_is_ignored`: no llega ningún `Seeked` y la posición no salta.
  - `live_resume_reprepares`: Pause y luego Play llaman a `prepare` 2 veces y el siguiente segmento pedido es el 0.
  - `stream_title_event_emitted`: un segmento con `title: Some("A - B")` produce `Event::StreamTitle { title: "A - B", .. }`.
  - `track_changed_reports_live`.
- [ ] **Step 2:** `cargo test -p player --test engine` → FALLAN.
- [ ] **Step 3: implementar.** Con `live`, `nseg` es `usize::MAX` y `start_at` se ignora. El cálculo de posición usa la duración nominal del segmento. `maybe_preload` no hace nada si la pista actual es en directo.
- [ ] **Step 4:** `cargo test --workspace` → PASA, incluidas las pruebas de gapless y precarga de Apple.
- [ ] **Step 5:** commit `feat(player): pistas en directo y título del stream`.

### Task 2: `http-source`: listas `.pls`/`.m3u` y lector ICY

**Files:**
- Create: `crates/http-source/src/playlist.rs`, `crates/http-source/src/icy.rs`
- Test: `crates/http-source/tests/playlist.rs`, `crates/http-source/tests/icy.rs`

**Interfaces:**
- Produces:
  - `playlist::is_playlist(url: &str, content_type: Option<&str>) -> bool`: es `true` con las extensiones `.pls` y `.m3u`, y con los tipos `audio/x-scpls`, `audio/x-mpegurl` y `audio/mpegurl`. Un `.m3u8` no es lista: es HLS.
  - `playlist::first_stream(body: &str, base: &str) -> Option<String>`: para PLS, `File1=`; para M3U, la primera línea que no es comentario. Las rutas relativas se resuelven contra `base`.
  - `playlist::is_hls(url: &str, content_type: Option<&str>) -> bool`.
  - `icy::IcyReader<R: Read>::new(inner: R, metaint: Option<usize>, title: Arc<Mutex<Option<String>>>)`: implementa `Read`, devuelve solo audio y escribe en `title` cada `StreamTitle` nuevo.
  - `icy::parse_stream_title(block: &[u8]) -> Option<String>`.
- [ ] **Step 1: tests que fallan:**
  - `pls_first_file`, `m3u_skips_comments_and_resolves_relative` y `m3u8_is_hls_not_playlist`.
  - `icy_strips_metadata_blocks`: con `metaint = 16`, el audio de salida es idéntico al original sin los bloques.
  - `icy_reports_title_changes`, `icy_title_latin1_fallback` (`b"StreamTitle='Caf\xe9';"` → «Café») y `icy_without_metaint_passthrough`.
- [ ] **Step 2:** `cargo test -p http-source` → FALLAN.
- [ ] **Step 3:** implementar. El bloque ICY mide `1 byte × 16`. Un título vacío no se notifica.
- [ ] **Step 4:** `cargo test -p http-source` → PASA.
- [ ] **Step 5:** commit `feat(http-source): listas pls/m3u y lector ICY`.

### Task 3: `LiveSource`: radio por HTTP

**Files:**
- Create: `crates/http-source/src/live.rs` (exportado en `lib.rs`)
- Test: `crates/http-source/tests/live_source.rs`, ampliando `tests/support/mod.rs` con una ruta de stream ICY que puede cortarse tras N bytes

**Interfaces:**
- Consumes: `UrlResolver`, `ResolvedAudio` (de `plain.rs`), `playlist`, `icy` (Tarea 2) y `PreparedTrack.live`/`SegmentData.title` (Tarea 1).
- Produces:
  - `LiveSource::new(http: reqwest::Client, resolver: Arc<dyn UrlResolver>, rt: tokio::runtime::Handle) -> Self` y `impl TrackSource`.
  - `pub const LIVE_SEGMENT: Duration = Duration::from_secs(5)`.
  - `pub const RECONNECTS: u32 = 3`, con una espera de 1 s entre intentos.
- Comportamiento:
  - `prepare` resuelve la URL. Si es lista, la descarga y toma `first_stream`, con un máximo de 2 saltos de lista.
  - Abre un `GET` normal (sin `Range`) con `Icy-MetaData: 1`.
  - HLS, `application/ogg`, `audio/ogg` y `audio/opus` → `Format("formato no soportado")`. 404/410 → `Unavailable`. Red → `Network`.
  - Prueba el contenido con symphonia (hint por `Content-Type`: `audio/mpeg` → mp3; `audio/aac`/`audio/aacp` → adts).
  - Devuelve `live: true`, `duration: ZERO` y `segment_durations: vec![LIVE_SEGMENT]`.
  - `segment_timed(i)` lee paquetes hasta sumar ≥ `LIVE_SEGMENT` de audio, contado en muestras, y pone `title` si cambió.
  - Ante un error de red o un EOF se reconecta: se reabre la URL, se vuelve a probar el formato y se sigue. Tras `RECONNECTS` intentos fallidos → `Network`.
  - Solo se lee cuando el motor pide.
- [ ] **Step 1: tests que fallan:**
  - `live_mp3_yields_segments_with_title`: un MP3 silencioso de `test_support::silent_mp3` servido con `icy-metaint` da 3 segmentos seguidos con frames, y el primero trae `title`.
  - `live_without_icy_plays`.
  - `live_resolves_pls`.
  - `live_rejects_hls` (`Format`) y `live_404_unavailable`.
  - `live_reconnects_after_drop`: el servidor corta tras N bytes en la 1.ª conexión y la 2.ª sirve bien; los segmentos siguen.
  - `live_gives_up_after_retries`: el servidor corta siempre → `Network` sin colgarse; el test lleva un timeout de 15 s.
- [ ] **Step 2:** `cargo test -p http-source --test live_source` → FALLAN.
- [ ] **Step 3:** implementar. Reutiliza `io_to_source` y `sym_to_source` de `plain.rs`; si hace falta, muévelos a un módulo común.
- [ ] **Step 4:** `cargo test -p http-source` → PASA.
- [ ] **Step 5:** commit `feat(http-source): fuente de radio en directo con ICY y reconexión`.

### Task 4: crate `radio`: modelo y almacén

**Files:**
- Create: `crates/radio/{Cargo.toml, src/lib.rs, src/model.rs, src/store.rs}` (miembro del workspace)
- Test: `crates/radio/tests/store.rs`

**Interfaces:**
- Produces:
  - `model::TRACK_PREFIX = "radio:"`, `track_id(station_id) -> String` y `station_of(track_id) -> Option<&str>`.
  - `url_station_id(url) -> String`: 16 hex de sha256.
  - `Station { id, name, url, homepage: Option<String>, favicon_url: Option<String>, codec: Option<String>, bitrate: Option<u32>, country: Option<String>, source: StationSource, favorite: bool, added_at: i64 }`, con `enum StationSource { RadioBrowser, Url }`.
  - `Store::open(path)` y `Store::open_in_memory()`. `user_version` 1. Un esquema desconocido da `StoreError::UnknownSchema` y no se toca el fichero.
  - `upsert(&Station)` conserva `favorite`, `set_favorite(id, bool)`, `favorites() -> Vec<Station>` (por nombre), `station(id) -> Option<Station>` y `remove(id)`.
  - `impl http_source::UrlResolver for Store`: `radio:<id>` → `ResolvedAudio { url, duration_hint: None }`; cualquier otro id → `None`.
- [ ] **Step 1: tests que fallan:**
  - `upsert_keeps_favorite`, `favorites_sorted_by_name` y `url_station_id_is_stable_16_hex`.
  - `unknown_schema_is_not_wiped`: un fichero con `user_version` 99 → error, y el fichero sigue intacto.
  - `resolver_maps_radio_ids_only`.
- [ ] **Step 2:** `cargo test -p radio` → FALLAN.
- [ ] **Step 3:** implementar, siguiendo el patrón de `crates/podcasts/src/store.rs`.
- [ ] **Step 4:** `cargo test -p radio` → PASA.
- [ ] **Step 5:** commit `feat(radio): modelo y almacén de emisoras`.

### Task 5: `radio`: búsqueda, alta por URL y aviso de escucha

**Files:**
- Create: `crates/radio/src/{search.rs, service.rs}`
- Test: `crates/radio/tests/{search.rs, service.rs}`, con un servidor de test copiado en `tests/support/mod.rs` y un fixture JSON real recortado

**Interfaces:**
- Consumes: `Store` (Tarea 4) y `http_source::playlist` (Tarea 2).
- Produces:
  - `parse_search(json: &[u8]) -> Result<Vec<Station>, RadioError>`. Mapea `stationuuid`, `name` (sin espacios sobrantes), `url_resolved` (o `url` si falta), `homepage`, `favicon` (vacío → `None`), `codec`, `bitrate` (0 → `None`) y `countrycode`. Descarta `hls == 1` y los codecs que no sean MP3, AAC o AAC+.
  - `enum RadioError { Offline, Http(String), Status(u16), Json(String), Unsupported, NotAudio, Store(StoreError) }`. `Offline` sale de `reqwest::Error::is_connect() || is_timeout()`.
  - `Radio::new(store: Arc<Store>, http: reqwest::Client)`, `.with_base(String)` (por defecto `https://all.api.radio-browser.info`) y `.store()`.
  - `async search(&self, term: &str) -> Result<Vec<Station>, RadioError>` sobre `GET {base}/json/stations/search?name=…&hidebroken=true&order=votes&reverse=true&limit=30`. Los resultados que ya están en el almacén se devuelven con su `favorite`.
  - `set_favorite(&self, st: &Station, fav: bool) -> Result<(), RadioError>`: hace upsert y marca.
  - `async add_by_url(&self, name: &str, url: &str) -> Result<Station, RadioError>`:
    - Hace un GET de comprobación de unos KiB; si es lista, sigue a `first_stream`.
    - HLS, Ogg y Opus → `Unsupported`. Un tipo que no es `audio/*` (p. ej. `text/html`) → `NotAudio`.
    - Si la comprobación pasa, guarda la emisora con `source: Url` y `favorite: true`.
  - `fn clicked(&self, station_id: &str)`: avisa a radio-browser (`GET {base}/json/url/{uuid}`) sin bloquear y sin propagar errores; solo para `RadioBrowser`.
- [ ] **Step 1: tests que fallan:**
  - `parse_search_filters_hls_and_codecs` y `search_hits_local_server`.
  - `search_marks_known_favorites`.
  - `add_by_url_saves_favorite`, `add_by_url_follows_pls` y `add_by_url_rejects_html_and_hls`.
- [ ] **Step 2:** `cargo test -p radio` → FALLAN.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test -p radio` → PASA.
- [ ] **Step 5:** commit `feat(radio): búsqueda en radio-browser y alta por URL`.

### Task 6: Cableado en la app: fuente, metadatos, barra, cola y MPRIS en directo

**Files:**
- Modify: `crates/app/src/runtime.rs`: `Services.radio: Arc<radio::Radio>`, `Services.radio_error: Option<String>`, `radios.db` y la ruta `radio:` → `LiveSource` con el mismo cliente HTTP de podcasts.
- Modify: `crates/app/src/views/ctx.rs` (`request_meta`), `crates/app/src/mpris_meta.rs`, `crates/app/src/vm/player.rs`, `crates/app/src/views/player_bar.rs` y `crates/app/src/views/queue.rs`.
- Modify: `crates/mpris/src/{map.rs, server.rs}`.
- Create: `crates/app/src/vm/radio_meta.rs`.
- Test: `crates/app/tests/radio_vm.rs` y `crates/mpris/tests/…` (los que ya existan para `map`).

**Interfaces:**
- Consumes: Tareas 1, 3, 4 y 5.
- Produces:
  - `vm::radio_meta::station_meta(store: &radio::store::Store, ids: &[String]) -> HashMap<String, library::TrackMeta>`. El título es el nombre de la emisora, `artist` = nombre de la emisora, `album` = «Radio», `duration` = 0 y `artwork` = favicon (`Artwork { url, width: 0, height: 0 }`).
  - `PlayerVm`:
    - Con `live`, `time_text()` devuelve «En directo» y `can_seek()` devuelve `false`.
    - `StreamTitle` del id actual → `title()` devuelve el título del stream y `artist()` el nombre de la emisora.
    - Un `TrackChanged` nuevo lo reinicia.
    - Usa los nombres de método que ya tenga `PlayerVm`; si no existen, créalos.
  - Barra: con `live`, la barra de avance no responde y en lugar del tiempo se lee «En directo».
  - Cola: la fila de la emisora dice «En directo» en vez de la duración.
  - MPRIS:
    - Con `snapshot.live` se omite `mpris:length` y `CanSeek` = false.
    - `Event::StreamTitle` → `xesam:title` = título del stream y `xesam:artist` = nombre de la emisora, con aviso de cambio.
    - Se reinicia en `TrackChanged`.
  - `ctx.play_station(station_id: &str)`: `Command::Load { queue: vec![track_id], start: 0 }` y después `radio.clicked`.
  - Error `Format("formato no soportado")` de una pista `radio:` → toast «Formato no soportado».
- [ ] **Step 1: tests que fallan:**
  - `station_meta_uses_name_and_favicon`.
  - `player_vm_live_shows_en_directo_and_no_seek`.
  - `player_vm_stream_title_overrides_and_resets`.
  - En `mpris`: `map_live_omits_length` y `map_stream_title`.
- [ ] **Step 2:** `cargo test -p app --test radio_vm` y `cargo test -p mpris` → FALLAN.
- [ ] **Step 3:** implementar y cablear.
- [ ] **Step 4:** `cargo test --workspace` → PASA; `cargo build -p app` sin warnings nuevos.
- [ ] **Step 5:** commit `feat(app): radio en el motor, barra, cola y MPRIS en directo`.

### Task 7: Página Radio

**Files:**
- Modify: `crates/app/src/views/sidebar.rs` (`ID_STATIONS = "stations"`; nueva entrada `e(ID_STATIONS, "Radio", "network-wireless-symbolic", true)` justo después de Podcasts, en la misma sección; la entrada oculta `ID_RADIO` no se toca) y `crates/app/src/views/mod.rs`.
- Create: `crates/app/src/views/radio.rs` y `crates/app/src/vm/radio.rs`.
- Test: `crates/app/tests/radio_vm.rs` (añadir).

**Interfaces:**
- Consumes: `Services.radio`, `ctx.play_station`, y el patrón de `views/podcasts.rs`: rejilla, debounce de 300 ms, `gen` para descartar respuestas viejas, `load_art` con URL tal cual.
- Produces:
  - La página `pages.register(ID_STATIONS, &tr("Radio"), …)`. Arriba lleva un `SearchEntry` con el texto «Buscar emisoras» y un botón «Añadir URL». Debajo, la rejilla:
    - Con el campo vacío muestra las favoritas.
    - Al escribir muestra los resultados.
  - Tarjeta: favicon, o el icono `network-wireless-symbolic` si no hay; el nombre; y en una línea secundaria `«{codec} {bitrate}»`, o el país si falta el codec.
  - Clic → `play_station`. Clic derecho → «Reproducir» y «Añadir a favoritas» o «Quitar de favoritas», según `favorite`.
  - Diálogo «Añadir URL» (`adw::AlertDialog` con dos `EntryRow`, «Nombre» y «URL»). Al pulsar «Añadir» se llama a `add_by_url`:
    - `Unsupported` → «Formato no soportado».
    - `NotAudio` → «La URL no es una emisora de audio».
    - `Offline` → «Sin conexión».
    - Cualquier otro error → «No se pudo añadir la emisora».
  - `vm::radio::{GridMode, mode_for, empty_text, card_subtitle(&Station) -> String, error_text(&RadioError) -> String}`. Los textos vacíos son «Busca una emisora o añade una URL» y «Sin resultados».
  - Si `Services.radio_error` es `Some`, se muestra un toast una vez al abrir la página.
- [ ] **Step 1: tests que fallan:**
  - `stations_entry_follows_podcasts`: `SECTIONS[2].entries[1].id == ID_STATIONS`.
  - `card_subtitle_codec_or_country`.
  - `radio_error_texts`.
  - `radio_mode_for_trims`.
- [ ] **Step 2:** `cargo test -p app` → FALLAN.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → PASA. Comprobación por Broadway (`gtk4-broadwayd :5`, `GDK_BACKEND=broadway BROADWAY_DISPLAY=:5 target/debug/atemusic`, http://localhost:8085):
  - Buscar «nectarine» muestra tarjetas.
  - Pulsar una emisora hace que suene, y la barra dice «En directo» con el título del stream.
  - No marques favoritas en la base real del usuario, o desmárcalas al acabar.
- [ ] **Step 5:** commit `feat(app): página Radio con búsqueda, favoritas y alta por URL`.

### Task 8: Buscador general con podcasts y radios

**Files:**
- Modify: `crates/app/src/vm/search.rs` (secciones nuevas), `crates/app/src/views/search.rs` y `crates/app/src/views/actions.rs` (menú de las filas nuevas)
- Test: `crates/app/tests/` (el fichero de tests de `vm::search` que ya exista)

**Interfaces:**
- Consumes: `Podcasts::{search, subscribe, refresh}`, `podcast_detail::open(ctx, ShowRef)`, `ctx.play_episode`, `Radio::{search, set_favorite}` y `ctx.play_station`.
- Produces:
  - `SectionKind::{Podcasts, Radios}` y `SectionItems::{Podcasts(Vec<podcasts::SearchHit>), Radios(Vec<radio::model::Station>)}`. Van **después** de Playlists, con el mismo recorte `MAX_PER_SECTION` y el mismo «Ver todas». Top Results no cambia.
  - `SearchVm` guarda por separado los resultados de Apple, de podcasts y de radios, todos de la misma `QueryId`:
    - `on_podcasts(q, Result<Vec<SearchHit>, String>)` y `on_radios(q, Result<Vec<Station>, String>)` descartan las consultas viejas.
    - Una sección que falla no se muestra, y no tapa las demás.
    - El estado «Sin resultados» solo aparece cuando han llegado las tres respuestas y todas están vacías.
  - `spawn_query` lanza las tres búsquedas a la vez. El país de iTunes es `library.storefront()`.
  - Fila de podcast:
    - Subtítulo `«Podcast · {autor}»`.
    - Un clic → `podcast_detail::open(ShowRef::Hit)`.
    - Menú «…»: «Suscribirse» o «Cancelar suscripción» (según el almacén), «Ir al podcast» y «Reproducir el último episodio». Este último hace `refresh(feed_url)` si hace falta, toma el primer episodio de `store.episodes(show_id)` (el más reciente) y llama a `ctx.play_episode`.
  - Fila de radio:
    - Subtítulo `«Radio · {codec} {bitrate}»`.
    - Doble clic → `play_station`.
    - Menú «…»: «Reproducir» y «Añadir a favoritas» o «Quitar de favoritas».
  - El estado vacío del buscador dice «Buscar», en lugar de «Buscar en Apple Music».
- [ ] **Step 1: tests que fallan:**
  - `sections_order_includes_podcasts_and_radios_last`.
  - `stale_podcast_results_are_ignored`.
  - `failed_radio_section_hides_only_itself`.
  - `no_results_only_when_all_three_empty`.
- [ ] **Step 2:** `cargo test -p app` → FALLAN.
- [ ] **Step 3:** implementar.
- [ ] **Step 4:** `cargo test --workspace` → PASA. Comprobación por Broadway: buscar «la ruina» muestra la sección Podcasts, y buscar «nectarine» muestra la sección Radios. Comprueba también los dos menús «…».
- [ ] **Step 5:** commit `feat(app): el buscador general encuentra podcasts y radios`.

### Task 9: Pruebas manuales y paquete

**Files:**
- Create: `docs/plans/2026-11-29-radio-manual-checklist.md`

- [ ] **Step 1:** escribir la lista de comprobación. Debe cubrir:
  - Nectarine (MP3), Streaming Soundtracks (vía `.pls`) y una radio de videojuegos.
  - El título del stream en la barra y en GNOME, y «En directo».
  - Pausa larga, reanudar y comprobar que vuelve al directo.
  - Cortar la red y volver a conectarla.
  - Añadir por URL, tanto una buena como un `.m3u8`.
  - Favoritas: marcar, quitar y reabrir la app.
  - En el buscador general, podcasts y radios con sus menús «…».
  - La RAM tras 30 min de radio (`--measure 1800`) debe quedarse plana.
  - Volver a la música y a los podcasts y comprobar que suenan igual.
- [ ] **Step 2:** regenerar el paquete (`packaging/make-dist.sh`) e instalarlo con el `install.sh` del tarball.
- [ ] **Step 3:** commit `docs: lista de pruebas manuales de radio`.
