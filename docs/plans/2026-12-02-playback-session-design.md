# Módulo `PlaybackSession` — diseño

Fecha: 2026-12-02. Origen: revisión `improve-codebase-architecture`, candidato 2 («Split the
playback session out of UiCtx»), tras fusionar el candidato 1 (`AppleStation`, ver
`2026-12-02-apple-station-design.md`). Vocabulario: **módulo**, **interfaz**, **profundidad**,
**seam**, **adaptador**, **apalancamiento**, **localidad**. Términos del dominio en `GLOSSARY.md`.

## Problema

`UiCtx::dispatch` (`views/ctx.rs`) coordina en secuencia: aplicar el evento a `PlayerVm`, decidir
qué hace la emisora Apple, guardar progreso de podcasts (`ProgressTracker`), reanudar un episodio
(`ResumeGate`), invalidar «recientes» y avisar a los oyentes. Cada pieza está probada sola
(`vm/progress.rs`, `vm/station.rs`), pero **la coordinación solo se ejercita con un `Shell` GTK**.
Además `play_episode` y `play_station` repiten a mano «iniciar algo desactiva la emisora» y
`play_episode` es una excepción documentada de `send`.

## Objetivos / no-objetivos

- **Objetivo:** un módulo `PlaybackSession` que posea `AppleStation`, `ProgressTracker` y
  `ResumeGate`, reciba eventos e intenciones y devuelva efectos; coordinación probada sin GTK.
- **No-objetivos:** funciones nuevas; cambiar textos; mover `PlayerVm` (las vistas lo leen);
  tocar oyentes, seguidos, `engine_or_toast`, `toast_offline` ni `request_meta` (adaptador
  SQLite/Apple: queda en `UiCtx` como ejecutor del efecto `RequestMeta`).
- **Comportamiento observable idéntico.**

## Decisiones (acordadas con el usuario)

1. **Alcance:** coordinación de `dispatch` (emisora, progreso, resume, invalidar recientes) más
   las intenciones `play_episode`/`play_station`. `PlayerVm` sigue en `UiCtx`; la sesión recibe su
   snapshot (`PlayerSnapshot`, ya existente).
2. **Forma:** efectos como valores, mismo patrón que `AppleStation`. La sesión define
   `SessionEffect` plano (con `From<station::Effect>`); `AppleStation` pasa a ser interno de la sesión.
3. **Intenciones:** `play_episode(id)` y `play_station(id)` son entradas de la sesión. Ambas
   desactivan la emisora (`PhaseChanged(None)` si estaba activa); desaparece la excepción de
   `play_episode`. La consulta de posición en SQLite sigue fuera (la ejecuta `UiCtx` al recibir
   `PlayEpisode`).
4. **`request_meta`:** se queda en `UiCtx`.

## Interfaz objetivo (esbozo; lo concreta el plan)

```rust
// crates/app/src/vm/session.rs
pub enum SessionEffect {
    Send(Command), Toast(String), FetchBatch(BatchRequest), RequestMeta(Vec<String>),
    PhaseChanged(Option<String>),          // de AppleStation
    SaveProgress(Save),                    // guardar posición (fuera del hilo de GTK)
    ResumeSeek(String),                    // episodio: buscar posición guardada y hacer Seek
    PlayEpisode(String),                   // cargar progreso y enviar play_episode_command
    RadioClicked(String),                  // anotar clic en radio-browser
    InvalidateRecent,                      // Library::invalidate_recent_played
}
#[derive(Default)] pub struct PlaybackSession { /* AppleStation, ProgressTracker, ResumeGate */ }
impl PlaybackSession {
    pub fn on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot, now: Instant) -> Vec<SessionEffect>;
    pub fn begin_station(&mut self, station_id: &str, name: &str) -> Vec<SessionEffect>;
    pub fn on_batch(&mut self, req: BatchRequest, res: Result<Vec<Song>, String>, p: PlayerSnapshot) -> Vec<SessionEffect>;
    pub fn on_user_command(&mut self, cmd: &Command) -> Vec<SessionEffect>;
    pub fn play_episode(&mut self, episode_id: &str) -> Vec<SessionEffect>;
    pub fn play_station(&mut self, station_id: &str) -> Vec<SessionEffect>;
    pub fn stop_station(&mut self) -> Vec<SessionEffect>;
    pub fn on_shutdown(&self) -> Option<Save>;
    pub fn station_name(&self) -> Option<&str>;
}
```

Orden de efectos en `on_engine_event` (igual que `dispatch` hoy): efectos de la emisora →
`SaveProgress` por cada guardado → `ResumeSeek(ep)` si es `TrackChanged` y el gate lo pide →
`InvalidateRecent` si es `TrackChanged`. Los oyentes (`listeners.notify`) los avisa `UiCtx` al final.

## Restricciones

- Comportamiento idéntico; textos sin cambios; `cargo test --workspace` y clippy sin avisos nuevos.
- `Send` va directo al motor (no vuelve a pasar por `on_user_command`).
- `ProgressTracker`/`ResumeGate` mantienen sus tests y su API pública (otros tests los usan).
- Flujo: tareas en sesión nueva con Haiku/Sonnet; al fusionar, borrar `target/` del worktree.
