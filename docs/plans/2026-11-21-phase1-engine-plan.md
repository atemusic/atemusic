# atemusic Fase 1 (motor de reproducción) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un motor de reproducción sin interfaz (`player::Engine`) con cola, pausa, seek, volumen, gapless y precarga sobre Apple Music, validado con un CLI interactivo y una medición de 1 h.

**Architecture:** `player` define los traits `TrackSource` y `AudioSink` y el `Engine` (hilo propio, `Command` hacia dentro y `Event` hacia fuera). `apple-source` implementa `TrackSource` con `am-api` + `widevine` (gestor de sesiones). `PipeWireOutput` implementa `AudioSink`. `spike-cli` lo une todo.

**Tech Stack:** Rust stable 2021, tokio (2 workers), async-trait, ringbuf, crossterm (CLI), y lo ya usado en la Fase 0 (reqwest, symphonia, pipewire, libloading).

**Spec:** `docs/plans/2026-11-21-phase1-design.md` (y `2026-11-21-atemusic-design.md`, `2026-11-21-phase0-findings.md`).

## Global Constraints

- Siguen vigentes todas las Global Constraints de `docs/plans/2026-11-21-phase0-spike-plan.md`: Rust sin C++ propio, sin empaquetar el CDM, sin código GPL, tokens siempre redactados, `ATEMUSIC_MEDIA_USER_TOKEN`, flavor `28:ctrp256`, y el token de usuario solo hacia hosts `apple.com` o `*.apple.com`.
- Interfaz del CDM: solo la **10**.
- Valores fijos:
  - precarga a **20 s** del final de la pista;
  - reintentos de red **3×** con backoff de **0,5 s, 1 s y 2 s**;
  - "anterior" reinicia la canción si la posición es **> 3 s**;
  - atasco de la salida a los **2 s**;
  - eventos `Position` cada **500 ms**;
  - ring buffer de unos **500 ms**;
  - tokio con **2** worker threads.
- Ningún `unwrap`/`expect` sobre datos externos ni en el hilo del motor; los errores se convierten en `Event::Error`.
- `cargo` está en `~/.cargo/bin`. Cada tarea termina con `cargo test --workspace` en verde y sin avisos nuevos de `cargo clippy --workspace`.

## Review Focus

1. Un segmento falla a mitad de pista (red caída) → 3 reintentos, después `Event::Error` y salto a la siguiente; el motor nunca se cuelga. Test en la Tarea 6 (`segment_failure_skips_to_next`).
2. La salida se atasca (sink sin consumir) → `AudioSink::write` devuelve `OutputError::Stalled` en ≤ 2 s, y el motor pasa a `Paused` y emite `Event::Error`. Tests en la Tarea 2 (con un sink sin activar) y en la Tarea 6 (`stalled_sink_pauses`).
3. Seek más allá de la duración o negativo → se ajusta al rango [0, duración]; al final, pasa a la siguiente. Test en la Tarea 6 (`seek_clamps`).
4. Ráfaga de comandos (`Next` ×10 seguidos) → índice final correcto y `release` llamado una vez por cada `prepare`, sin sesiones colgadas. Test en la Tarea 6 (`next_spam_releases_every_track`).
5. La clave expira a mitad de pista (`decrypt` → `NoKey`) → se renueva la licencia una vez y se reintenta; si vuelve a fallar, error. Test en la Tarea 5 (`no_key_renews_once`).

## Ejecución (una sesión nueva por tarea)

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. `widevine`: gestor de sesiones | — | Sonnet |
| 2. `player::output`: ring buffer, flush, pausa, atasco | — | Sonnet |
| 3. `player`: edit list + `gapless::Trimmer` | — | Haiku |
| 4. `hls` claves por segmento + seek; `am-api` duración | — | Haiku |
| 5. `player::source` + crate `apple-source` | 1, 4 | Sonnet |
| 6. `player::Engine` | 2, 3, 5 | Sonnet (consejero Opus) |
| 7. CLI interactivo, medición, RAM y hallazgos | 6 | Sonnet |

Las tareas 1–4 van en paralelo en la misma carpeta. Cada una toca solo sus ficheros, añade en `crates/player/src/lib.rs` solo su línea `pub mod`, y hace commit solo de sus rutas.

---

### Task 1: `widevine` — gestor de sesiones

**Files:** Modify `crates/widevine/src/cdm.rs` y `crates/widevine/src/host.rs`; Test `crates/widevine/tests/sessions.rs` (unitarios) y `crates/widevine/tests/live_cdm.rs` (nuevos `#[ignore]`).

**Interfaces:**
- Produces:
  - Todos los métodos de `Cdm` pasan a `&self`, y `Cdm: Send + Sync` para poder usarlo como `Arc<Cdm>`.
  - `create_session` y `update_session` se mantienen con `&self`.
  - Nuevos: `pub fn close_session(&self, session_id: &str) -> Result<(), WidevineError>` y `pub fn decrypt(&self, s: &EncryptedSample) -> Result<Vec<u8>, WidevineError>`.
  - `impl Decryptor for Cdm` se mantiene.
  - `pub fn events(&self) -> std::sync::mpsc::Receiver<CdmEvent>`; solo puede llamarse una vez (la segunda devuelve error).
  - `pub enum CdmEvent { LicenseRenewal { session_id: String, message: Vec<u8> }, KeysChanged { session_id: String, has_usable_key: bool }, SessionClosed { session_id: String } }`.
  - `WidevineError::NoKey` cuando `Decrypt` devuelve `Status::NoKey`.
- Diseño fijado:
  - Las promesas se registran en un `HashMap<u32 /*promise_id*/, Pending>` del hilo del CDM, y cada `OnResolve*`/`OnReject` resuelve la suya, de modo que puede haber varias en vuelo.
  - Los `OnSessionMessage` de tipo `LicenseRenewal`, o que lleguen fuera de un `create_session`, se emiten como `CdmEvent`.
  - El mensaje de `LicenseRequest` de un `create_session` se devuelve como reto (comportamiento actual).

- [ ] **Step 1: Tests que fallan.**
  - `promise_map_resolves_out_of_order`: test unitario del registro de promesas extraído a una struct pura `PromiseTable`. Insertar las promesas 1 y 2, resolver primero la 2 y después la 1; cada una recibe su resultado.
  - `live_two_sessions_and_close` (`#[ignore]`): dos `create_session` con el PSSH público, ambos con reto de más de 100 bytes, y `close_session` de los dos con `Ok`.
- [ ] **Step 2:** `cargo test -p widevine` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p widevine` → PASS, y `cargo test -p widevine --test live_cdm -- --ignored` → PASS (CDM real; no necesita token).
- [ ] **Step 5: Commit** con `feat(widevine): multi-session manager with promise table and events`.

### Task 2: `player::output` — ring buffer, flush, pausa y atasco

**Files:** Create `crates/player/src/sink.rs`; Modify `crates/player/src/output.rs`; Test `crates/player/tests/output.rs`.

**Interfaces:**
- Produces:
  - En `sink.rs`, el trait:
    ```rust
    pub trait AudioSink: Send {
        fn configure(&mut self, sample_rate: u32, channels: u16) -> Result<(), OutputError>;
        fn write(&mut self, pcm: &[f32]) -> Result<(), OutputError>;
        fn flush(&mut self);
        fn pause(&mut self);
        fn resume(&mut self);
        fn set_volume(&mut self, v: f32);
        fn played_frames(&self) -> u64;
    }
    ```
    `write` bloquea mientras el buffer esté lleno, pero como mucho 2 s sin que avance `played_frames`; después devuelve `OutputError::Stalled`. `played_frames` cuenta frames realmente consumidos por PipeWire desde el último `configure` o `flush`. `flush` descarta lo pendiente y pone `played_frames` a 0.
  - `impl AudioSink for PipeWireOutput`, con `ringbuf` SPSC (sin `Mutex` en el callback RT) de unos 500 ms. `pause`/`resume` desactivan y activan el stream (`set_active`). `configure` con otra frecuencia o número de canales recrea el stream.
  - `OutputError::Stalled` (nuevo).
  - Se conservan `PipeWireOutput::open` y `drain`.
- [ ] **Step 1: Tests que fallan** (`#[ignore]` si necesitan PipeWire real; los que usan un sink pausado se ejecutan si hay PipeWire y se saltan con un mensaje si no):
  - `paused_sink_write_stalls_within_2s`: `configure(44100,2)`, `pause()` y `write` de 2 s de silencio → `Err(Stalled)` en menos de 2,5 s.
  - `flush_resets_played_frames`.
- [ ] **Step 2:** `cargo test -p player --test output` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p player` → PASS. `cargo run -p player --example tone` debe seguir sonando: adapta el ejemplo al trait si hace falta y pide al usuario que lo escuche.
- [ ] **Step 5: Commit** con `feat(player): lock-free pipewire sink with flush, pause and stall detection`.

### Task 3: `player` — edit list y `gapless::Trimmer`

**Files:** Modify `crates/player/src/fmp4.rs`; Create `crates/player/src/gapless.rs`; Test `crates/player/tests/gapless.rs` y `crates/player/tests/fmp4.rs` (nuevos tests).

**Interfaces:**
- Produces:
  - En `InitInfo`: `pub movie_timescale: u32` (de `mvhd`) y `pub edit: Option<EditList>`.
  - `pub struct EditList { pub media_time: i64, pub segment_duration: u64 }` (primera entrada no vacía de `moov/trak/edts/elst`, versiones 0 y 1; `segment_duration` en el `movie_timescale`).
  - En `gapless.rs`: `pub fn trim_params(init: &InitInfo) -> (u64 /*priming frames*/, Option<u64> /*valid frames*/)`. Convierte `media_time` (timescale de la pista) y `segment_duration` (timescale de la película) a frames de `sample_rate`. Sin `edit`, devuelve `(0, None)`.
  - `pub struct Trimmer` con `pub fn new(priming: u64, valid: Option<u64>, channels: u16) -> Self` y `pub fn push<'a>(&mut self, pcm: &'a [f32]) -> &'a [f32]`, que devuelve el subslice que queda tras descartar los primeros `priming` frames y todo lo que pase de `valid`.
- [ ] **Step 1: Tests que fallan:**
  - `trimmer_drops_priming_and_padding`: `new(2112, Some(44100), 2)`, empujando bloques de 1024 frames hasta 50 000. La salida total es exactamente 44 100 frames y el primer frame devuelto es el frame 2112 de la entrada.
  - `trimmer_without_edit_is_passthrough`.
  - `parses_elst_v0_and_v1`: con el helper `bx`, `elst` v0 (`media_time=2112`, `segment_duration=441000` con `movie_timescale=44100`) → `trim_params == (2112, Some(441000))` con `sample_rate=44100`.
  - `missing_edts_is_none`.
- [ ] **Step 2:** `cargo test -p player --test gapless --test fmp4` → FAIL.
- [ ] **Step 3: Implementar**, con lectura de cajas con límites comprobados, igual que el resto de `fmp4.rs`.
- [ ] **Step 4:** `cargo test -p player` → PASS.
- [ ] **Step 5: Commit** con `feat(player): edit list parsing and gapless trimmer`.

### Task 4: `hls` claves por segmento y seek; `am-api` duración

**Files:** Modify `crates/player/src/hls.rs`, `crates/am-api/src/playback.rs` y su fixture `crates/am-api/tests/fixtures/web_playback.json`; Test `crates/player/tests/hls.rs` y `crates/am-api/tests/playback.rs`.

**Interfaces:**
- Produces:
  - `Segment` gana `pub key: Option<KeyInfo>`: la `EXT-X-KEY` vigente en ese segmento; `METHOD=NONE` → `None` y no es un error.
  - `MediaPlaylist.key` se mantiene: es la primera clave, por compatibilidad con el CLI.
  - `pub fn segment_for_time(pl: &MediaPlaylist, t: std::time::Duration) -> Option<(usize, std::time::Duration /*offset dentro del segmento*/)>`. Con `t` mayor o igual que la duración total, devuelve `None`.
  - `pub fn total_duration(pl: &MediaPlaylist) -> std::time::Duration`.
  - `PlaybackInfo.duration_ms` se rellena desde `songList[0].assets[<flavor elegido>].metadata.duration` (en ms).
- [ ] **Step 1: Tests que fallan:**
  - `key_rotation_per_segment`: dos `EXT-X-KEY` intercaladas → `segments[0].key.uri != segments[2].key.uri`.
  - `method_none_clears_key`.
  - `segment_for_time_offsets`: con segmentos de 10 y 5,5 s, 12 s → `(1, 2s)`; 15,5 s → `None`.
  - `duration_from_metadata`: el fixture con `metadata.duration: 218000` → `Some(218000)`.
- [ ] **Step 2:** `cargo test -p player --test hls` y `cargo test -p am-api` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** Los dos → PASS; `cargo build --workspace` OK.
- [ ] **Step 5: Commit** con `feat(hls,am-api): per-segment keys, seek lookup, duration from metadata`.

### Task 5: `player::source` + crate `apple-source`

**Files:** Create `crates/player/src/source.rs`, `crates/apple-source/Cargo.toml`, `crates/apple-source/src/lib.rs`, `crates/apple-source/src/loader.rs` y `crates/apple-source/src/renew.rs`; Test `crates/apple-source/tests/renew.rs` y `crates/apple-source/tests/live.rs` (`#[ignore]`).

**Interfaces:**
- Consumes: `Cdm` (`&self`, `close_session`, `events`, `NoKey`) de la Tarea 1; `segment.key`, `segment_for_time` y `duration_ms` de la Tarea 4; `parse_init`/`parse_fragment` (Fase 0); `AppleMusicClient` (Fase 0).
- Produces en `player::source`:
  ```rust
  pub type TrackId = String; // adam-id del catálogo
  pub struct PreparedTrack {
      pub id: TrackId, pub duration: std::time::Duration,
      pub init: InitInfo, pub segment_durations: Vec<std::time::Duration>,
      pub handle: Box<dyn std::any::Any + Send + Sync>,
  }
  #[async_trait::async_trait]
  pub trait TrackSource: Send + Sync {
      async fn prepare(&self, id: &TrackId) -> Result<PreparedTrack, SourceError>;
      /// Frames AAC ya descifrados del segmento `index`.
      async fn segment(&self, track: &PreparedTrack, index: usize) -> Result<Vec<Vec<u8>>, SourceError>;
      async fn release(&self, track: PreparedTrack);
  }
  pub enum SourceError { Network(String), Auth(String), Drm(String), Format(String), Unavailable(String) }
  ```
  `SourceError::is_retryable()` es `true` solo para `Network`.
- Produces en `apple-source`:
  - `pub struct AppleSource` con `pub fn new(api: Arc<AppleMusicClient>, cdm: Arc<Cdm>, http: reqwest::Client) -> Self` e `impl TrackSource`.
  - `prepare` hace: webPlayback → certificado Widevine (pedido una vez y cacheado en `AppleSource`) → sesión + licencia → GET de la playlist → GET y `parse_init` del init.
  - `segment` descarga el byterange y descifra con la clave del segmento.
  - `release` llama a `close_session`.
  - Un hilo o tarea escucha `cdm.events()` y, ante `LicenseRenewal`, hace POST de la licencia y `update_session`.
  - En `renew.rs`: `#[async_trait] pub trait LicenseServer: Send + Sync { async fn license(&self, challenge: Vec<u8>, key_uri: &str, adam_id: &str) -> Result<Vec<u8>, SourceError>; }`, implementado para `AppleMusicClient`.
  - `pub async fn decrypt_with_renewal(dec: &dyn SampleDecrypt, server: &dyn LicenseServer, …)`: ante `NoKey`, renueva **una vez** y reintenta. Firma exacta a elección del implementador, pero testeable con fakes.
- [ ] **Step 1: Tests que fallan:**
  - `no_key_renews_once`: con un decryptor fake que devuelve `NoKey` la primera vez y `Ok` la segunda → `Ok`, y el servidor fake recibe exactamente 1 llamada.
  - `no_key_twice_is_error`: `NoKey` siempre → `Err(SourceError::Drm)` y 1 llamada al servidor.
  - `live_prepare_and_first_segment` (`#[ignore]`, requiere `ATEMUSIC_MEDIA_USER_TOKEN` y `ATEMUSIC_TEST_ADAM_ID`): `prepare` + `segment(0)` → más de 10 frames; después `release`.
- [ ] **Step 2:** `cargo test -p apple-source` → FAIL.
- [ ] **Step 3: Implementar.** Los reintentos de red **no** van aquí, sino en el `Engine`.
- [ ] **Step 4:** `cargo test -p apple-source` → PASS. Si el usuario tiene el token a mano, pídele que ejecute el test live en su terminal (sin pegar el token).
- [ ] **Step 5: Commit** con `feat(apple-source): TrackSource over Apple Music with license renewal`.

### Task 6: `player::Engine`

**Files:** Create `crates/player/src/engine/mod.rs`, `engine/queue.rs` y `engine/worker.rs`; Test `crates/player/tests/engine.rs` y `crates/player/tests/support/fakes.rs` (`FakeSource` con frames del fixture `sine440.aac`, `FakeSink` que acumula PCM).

**Interfaces:**
- Consumes: `TrackSource`/`PreparedTrack` (Tarea 5), `AudioSink` (Tarea 2), `Trimmer`/`trim_params` (Tarea 3), `AacDecoder` (Fase 0).
- Produces:
  ```rust
  pub enum Command { Load { queue: Vec<TrackId>, start: usize }, Play, Pause, TogglePause,
      Next, Previous, Seek(Duration), SetVolume(f32), Enqueue(Vec<TrackId>), PlayNext(TrackId),
      Remove(usize), Move { from: usize, to: usize }, Stop, Shutdown }
  pub enum PlaybackState { Stopped, Buffering, Playing, Paused }
  pub enum Event { TrackChanged { index: usize, id: TrackId, duration: Duration },
      Position(Duration), State(PlaybackState), QueueChanged(Vec<TrackId>),
      Error { id: Option<TrackId>, message: String }, EndOfQueue }
  pub struct Engine;
  impl Engine { pub fn spawn(source: Arc<dyn TrackSource>, sink: Box<dyn AudioSink>,
      rt: tokio::runtime::Handle) -> (EngineHandle, std::sync::mpsc::Receiver<Event>); }
  #[derive(Clone)] pub struct EngineHandle;
  impl EngineHandle { pub fn send(&self, c: Command); }
  ```
- Comportamiento fijado:
  - Un hilo del motor gestiona estado, cola, decodificación y escritura al sink. La descarga y la preparación van en `rt`.
  - La posición se calcula con `played_frames`.
  - La precarga (`prepare` de la siguiente pista más su primer segmento) empieza a 20 s del final.
  - Al cambiar de pista sin cambio de formato, no se hace `flush`: así el gapless es real.
  - Seek: `segment_for_time`, `flush`, y se decodifican y descartan frames hasta la muestra exacta.
  - Siguiente/anterior según las Global Constraints.
  - Tras 3 reintentos fallidos de un segmento: `Event::Error` y paso a la siguiente pista.
  - `Stalled`: `State(Paused)` y `Event::Error`.
  - Cada `PreparedTrack` se libera con `release` exactamente una vez.
- [ ] **Step 1: Tests que fallan** (todos con fakes y en tiempo real reducido: el `FakeSink` consume al instante):
  - `plays_queue_gaplessly`: dos pistas fake → `TrackChanged` ×2 y `EndOfQueue`. El total de frames en el sink es la suma de los frames válidos de cada una, según `trim_params`.
  - `pause_and_resume`: tras `Pause` no llegan más frames al sink hasta `Play`.
  - `seek_lands_on_exact_frame`: `Seek(1.5s)` → el primer frame tras el flush corresponde al frame `1.5 * sr` del PCM de referencia.
  - `seek_clamps`: `Seek(999s)` → pasa a la siguiente pista o a `EndOfQueue`.
  - `previous_restarts_after_3s`.
  - `queue_edit_commands`: `Enqueue`/`PlayNext`/`Remove`/`Move` → `QueueChanged` con el orden esperado.
  - `segment_failure_skips_to_next`: `FakeSource` con un segmento que siempre falla con `Network` → 4 intentos, `Error` y `TrackChanged` a la siguiente.
  - `stalled_sink_pauses`.
  - `next_spam_releases_every_track`: 10 `Next` seguidos sobre una cola de 12 → índice 10 y `prepares == releases`.
- [ ] **Step 2:** `cargo test -p player --test engine` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** con `feat(player): playback engine with queue, seek, gapless and prefetch`.

### Task 7: CLI interactivo, medición, RAM y hallazgos

**Files:** Modify `crates/spike-cli/src/main.rs` (y módulos nuevos `crates/spike-cli/src/{interactive.rs,measure.rs}`); Create `docs/plans/2026-11-21-phase1-findings.md`.

**Interfaces:**
- Consumes: `Engine`, `AppleSource`, `PipeWireOutput`.
- CLI:
  - `atemusic-spike queue <id>… [--measure <segundos>] [--diag]`. El runtime tokio con `worker_threads(2)`.
  - Teclas (crossterm, modo raw y restaurado siempre al salir, también ante pánico o Ctrl+C):
    - espacio: pausa/reanudar
    - `n` / `p`: siguiente / anterior
    - `←` / `→`: seek ±10 s
    - `+` / `-`: volumen ±10 %
    - `q`: salir
  - Una línea de estado con pista, posición/duración, estado y volumen.
  - `--measure N`: cada 10 s añade a `measure.csv` (ignorado por git) `t,rss_kb,cpu_pct`, a partir de `/proc/self/statm` y `/proc/self/stat`. Al terminar imprime RSS máximo, CPU media y el desglose de `/proc/self/smaps_rollup` y de las 10 mayores entradas de `/proc/self/smaps` por RSS, con los nombres de fichero.
  - `play <id>` se mantiene.
- [ ] **Step 1: Implementar el CLI.** `cargo build --release -p spike-cli` → OK.
- [ ] **Step 2: Investigar la RAM.** Medir RSS en reposo: con el CDM cargado y sin sesión, y sin cargar el CDM (flag oculto `--no-cdm` que solo inicializa red y salida). Aplicar las reducciones baratas que se justifiquen con datos, por ejemplo:
  - `MALLOC_ARENA_MAX`/`mallopt(M_ARENA_MAX, 2)` vía `libc`;
  - features mínimas de reqwest/rustls;
  - buffers de segmentos acotados.
  
  Anotar el antes y el después de cada cambio.
- [ ] **Step 3: Prueba manual del usuario** en su terminal, sin pegar el token en el chat: `queue` con 3–4 canciones; comprobar gapless entre pistas de un mismo álbum, seek, pausa, siguiente/anterior y volumen.
- [ ] **Step 4: Medición de 1 h** a cargo del usuario: `--measure 3600` con una cola larga.
- [ ] **Step 5: Escribir `docs/plans/2026-11-21-phase1-findings.md`** con:
  - resultado de cada comprobación del Step 3;
  - RSS máximo y CPU media de 1 h;
  - desglose de la RAM y efecto de cada reducción;
  - recomendación sobre el objetivo de 80 MB (mantener o revisar, con datos);
  - problemas encontrados.
- [ ] **Step 6: Commit** con `feat(spike): interactive queue CLI, measurement and phase 1 findings`.
