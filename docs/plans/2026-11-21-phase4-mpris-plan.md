# atemusic Fase 4 (MPRIS) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un servidor MPRIS2 en D-Bus conectado al motor, para que los controles multimedia de GNOME y las teclas multimedia controlen atemusic. Se integra ya en `atemusic-spike queue` y quedará listo para la interfaz (Fase 3b).

**Architecture:** `crates/mpris` publica `org.mpris.MediaPlayer2.atemusic` con `mpris-server` (sobre zbus). Lee el estado con `EngineHandle::snapshot()`, se suscribe a los `Event` del motor (que le reenvía su dueño) y envía `Command`. Los metadatos de pista vienen de un trait `MetadataSource`, que implementará `library` (Fase 3a). Hasta entonces sirve una implementación mínima con solo el id.

**Tech Stack:** `mpris-server` (versión estable más reciente con zbus 5), tokio, y `dbus-run-session` para los tests de integración (instalado en la máquina).

**Spec:** `docs/plans/2026-11-21-atemusic-design.md` §5.6. API del motor tras las correcciones de la Fase 1: `Event::{Seeked, Volume}`, `EngineHandle::snapshot()` y `EngineError`.

**Nota del orquestador:** la Fase 4 se adelanta a la 3b porque no necesita GTK. Las decisiones son del orquestador.

## Global Constraints

- Las de las fases anteriores siguen vigentes; `cargo` está en `~/.cargo/bin`.
- Nombre en el bus: `org.mpris.MediaPlayer2.atemusic`; `Identity`: `atemusic`; `DesktopEntry`: `atemusic`.
- `mpris:trackid`: `/org/atemusic/track/<qid>`. Se usa el id estable de la cola, no el adam-id, para que una canción repetida en la cola tenga ids distintos. Si el snapshot no expone `qid`, se usa `/org/atemusic/track/<index>_<adam-id>`.
- Propiedades:
  - `CanPlay`, `CanPause`, `CanSeek` y `CanControl`: `true` si hay cola.
  - `CanGoNext` y `CanGoPrevious`: según la posición en la cola.
  - `Shuffle` y `LoopStatus`: no se implementan (devuelven sus valores por defecto y no son escribibles).
- Unidades: posiciones en **microsegundos** (`i64`). `Seek(offset)` es relativo; `SetPosition(trackid, pos)` se ignora si el trackid no es el actual (lo exige la spec de MPRIS). `Volume` va de 0.0 a 1.0.
- Señales: `PropertiesChanged` cuando cambia el estado, la pista, el volumen o la cola; `Seeked` solo con `Event::Seeked`, **no** con cada `Position`.
- `mpris:artUrl`: `file://` de la carátula cacheada cuando la haya; si no, la URL https de la plantilla a 512 px.

## Review Focus

1. Ya existe otro servicio con el mismo nombre en el bus (otra instancia) → se registra `org.mpris.MediaPlayer2.atemusic.instance<pid>` según la spec, sin fallar. Test en la Tarea 1 (`second_instance_uses_suffix`).
2. Sin bus de sesión (por SSH o sin entorno gráfico) → MPRIS se desactiva con un aviso y el reproductor sigue funcionando. Test en la Tarea 1 (`no_session_bus_is_non_fatal`, con `DBUS_SESSION_BUS_ADDRESS` inválido).
3. `SetPosition` con un trackid antiguo → se ignora. Test en la Tarea 1.
4. `Seek` más allá del final → pasa a la siguiente pista (comportamiento del motor) y no hay pánico. Test en la Tarea 1.
5. Una pista sin metadatos (no cacheada) → `Metadata` lleva al menos `mpris:trackid` y `mpris:length`, y se actualiza cuando llegan los metadatos. Test en la Tarea 1.

## Ejecución

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. crate `mpris` | Correcciones de la Fase 1 (snapshot y eventos) | Sonnet |
| 2. Integración en `spike-cli queue` y en `library` como `MetadataSource` | 1, Fase 3a Tarea 2 | Haiku |

---

### Task 1: crate `mpris`

**Files:** Create `crates/mpris/{Cargo.toml,src/lib.rs,src/map.rs}`; Test `crates/mpris/tests/{map.rs,bus.rs}`.

**Interfaces:**
- Consumes: `player::engine::{EngineHandle, Command, Event, EngineSnapshot, PlaybackState}`.
- Produces:
  - `pub trait MetadataSource: Send + Sync { fn meta(&self, id: &str) -> Option<TrackInfo>; }` con `pub struct TrackInfo { pub title: String, pub artist: String, pub album: String, pub art_url: Option<String> }`, más `pub struct IdOnly` (devuelve `None`).
  - `pub struct MprisServer` con:
    - `pub async fn start(engine: EngineHandle, meta: Arc<dyn MetadataSource>) -> Result<MprisServer, MprisError>`
    - `pub fn on_event(&self, ev: &Event)`: el dueño le reenvía cada evento del motor.
    - `pub fn refresh_metadata(&self)`: para cuando llegan metadatos nuevos.
  - En `map.rs` (funciones puras, testeables sin bus):
    - `pub fn playback_status(s: PlaybackState) -> &'static str`: `Playing`, `Paused` o `Stopped`; `Buffering` se mapea a `Playing`.
    - `pub fn metadata(snapshot: &EngineSnapshot, meta: Option<&TrackInfo>) -> Vec<(String, zvariant::OwnedValue)>`, o el tipo `Metadata` de `mpris-server`.
    - `pub fn seek_target(pos_us: i64, offset_us: i64, len_us: i64) -> i64`, con mínimo 0.
- [ ] **Step 1: Tests que fallan:**
  - En `map.rs`:
    - `status_mapping`
    - `metadata_minimal_without_meta`: contiene `mpris:trackid` y `mpris:length` en µs.
    - `metadata_full_with_meta`
    - `seek_target_clamps_negative`
  - En `bus.rs`, cada test bajo `dbus-run-session` (lanzar el test con `dbus-run-session -- cargo test …`, o un helper que arranque `dbus-daemon --session --print-address` en el propio test), con un `EngineHandle` de un `Engine` real sobre los fakes de `player` (`FakeSource`/`FakeSink` de `crates/player/tests/support/fakes.rs`; si no son accesibles desde otro crate, exponerlos detrás de una feature `test-support` de `player`):
    - `play_pause_via_dbus`: llamar a `PlayPause` → el snapshot pasa a `Paused` y `PlaybackStatus` es `"Paused"`.
    - `next_via_dbus`
    - `set_position_ignores_stale_trackid`
    - `seeked_signal_on_seek`
    - `second_instance_uses_suffix`
    - `no_session_bus_is_non_fatal`
- [ ] **Step 2:** Los tests → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p mpris` (y el test de bus con `dbus-run-session`) → PASS; `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** con `feat(mpris): MPRIS2 server bridged to the playback engine`.

### Task 2: integración

**Files:** Modify `crates/spike-cli/src/interactive.rs` y `crates/library/src/lib.rs` (o `crates/mpris/src/library_meta.rs` detrás de una feature, para no crear dependencias circulares).

**Interfaces:**
- `impl MetadataSource for Library`, con `track_meta_cached` + `artwork_file` (si la carátula no está cacheada, devuelve la URL https y lanza la descarga para la próxima vez).
- `atemusic-spike queue` arranca `MprisServer`, le reenvía los eventos del motor y llama a `refresh_metadata` cuando `library` resuelve los metadatos de la pista actual.
- [ ] **Step 1: Implementar.** `cargo build --release -p spike-cli` → OK; `cargo test --workspace` → PASS.
- [ ] **Step 2:** Añadir al checklist manual (`docs/plans/2026-11-21-phase2-manual-checklist.md`, sección «MPRIS») estas comprobaciones: con `queue` sonando, los controles multimedia de GNOME muestran el título y la carátula, la tecla play/pausa funciona, y `playerctl -p atemusic next` funciona (si `playerctl` está instalado).
- [ ] **Step 3: Commit** con `feat(spike): expose queue playback over MPRIS`.
