# PlaybackSession Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un módulo `PlaybackSession` (efectos como valores) que coordine emisora Apple, progreso de podcasts, resume y «recientes», probado sin GTK; `UiCtx` queda como ejecutor.

**Architecture:** Nuevo `crates/app/src/vm/session.rs`. Posee `AppleStation`, `ProgressTracker` y `ResumeGate`; cada entrada devuelve `Vec<SessionEffect>`. `UiCtx` conserva `PlayerVm`, oyentes, `request_meta`, `engine_or_toast` y ejecuta los efectos.

**Tech Stack:** Rust, crate `app` (`cargo test -p app`), `player::engine::{Command, Event}`.

**Spec:** `docs/plans/2026-12-02-playback-session-design.md` (leer entero; decisiones 1-4 vinculantes). Precedente: `docs/plans/2026-12-02-apple-station-{design,plan}.md` y `crates/app/src/vm/station.rs` (patrón de efectos, `PlayerSnapshot`, `BatchRequest`).

## Global Constraints

- Comportamiento observable idéntico; textos sin cambios.
- Orden de efectos de `on_engine_event`: emisora → `SaveProgress`* → `ResumeSeek` → `InvalidateRecent` (igual que `UiCtx::dispatch`).
- `play_episode`: `expect_positioned(id)` en el gate; `play_station`: orden `PhaseChanged(None)?` → `Send(Load{queue:[radio::model::track_id(id)], start:0})` → `RadioClicked(id)`.
- `ProgressTracker` y `ResumeGate` no cambian de API ni pierden tests.
- `cargo test --workspace` y `cargo clippy --workspace --all-targets` sin avisos nuevos. Commits en español (`feat(app): …`/`refactor(app): …`) con `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- Rama/worktree `feat/playback-session`; al fusionar, borrar `target/` del worktree.

## Review Focus

- `TrackChanged` de un episodio sin emisora activa: guardados + `ResumeSeek` + `InvalidateRecent`, en ese orden → Tarea 2.
- `TrackChanged` de una pista Apple/radio: ni `ResumeSeek` ni `SaveProgress`, pero sí `InvalidateRecent` → Tarea 2.
- `play_episode` / `play_station` con emisora activa emiten `PhaseChanged(None)`; sin emisora, no → Tarea 1.
- `on_shutdown` devuelve el guardado del episodio en curso y `None` sin él → Tarea 1.
- Un `Load` del usuario sigue desactivando la emisora (vía `on_user_command`) → Tarea 1.

---

### Task 1: `PlaybackSession` — intenciones y delegación a la emisora

**Files:**
- Create: `crates/app/src/vm/session.rs`
- Modify: `crates/app/src/vm/mod.rs` (declarar `pub mod session;`)
- Test: `mod tests` de `session.rs`

**Interfaces:**
- Consumes: `vm::station::{AppleStation, Effect, BatchRequest, PlayerSnapshot}`, `vm::progress::{ProgressTracker, ResumeGate, Save}`, `radio::model::track_id`.
- Produces:
  - `pub enum SessionEffect { Send(Command), Toast(String), FetchBatch(BatchRequest), RequestMeta(Vec<String>), PhaseChanged(Option<String>), SaveProgress(Save), ResumeSeek(String), PlayEpisode(String), RadioClicked(String), InvalidateRecent }` (`Debug, Clone, PartialEq`; `Save` ya implementa `PartialEq`) y `impl From<station::Effect> for SessionEffect`.
  - `#[derive(Default)] pub struct PlaybackSession` con `new()`, `begin_station(&mut self, &str, &str) -> Vec<SessionEffect>`, `on_batch(&mut self, BatchRequest, Result<Vec<Song>, String>, PlayerSnapshot) -> Vec<SessionEffect>`, `on_user_command(&mut self, &Command) -> Vec<SessionEffect>`, `stop_station(&mut self) -> Vec<SessionEffect>`, `play_episode(&mut self, &str) -> Vec<SessionEffect>`, `play_station(&mut self, &str) -> Vec<SessionEffect>`, `on_shutdown(&self) -> Option<Save>`, `station_name(&self) -> Option<&str>`.

- [ ] **Step 1: Tests que fallan** (prefijo `session_`): `session_begin_station_delegates` (== efectos de `AppleStation::begin`, convertidos), `session_on_batch_delegates_first_batch` (Load+RequestMeta+Toast), `session_play_episode_stops_active_station_and_expects_positioned` (con emisora activa → `[PhaseChanged(None), PlayEpisode(id)]`; sin emisora → `[PlayEpisode(id)]`; y tras ello un `TrackChanged` del episodio se aceptará como «posicionado» — se comprueba en la Tarea 2), `session_play_station_orders_effects` (con emisora activa → `[PhaseChanged(None), Send(Load{queue:[track_id], start:0}), RadioClicked(id)]`; sin → sin el primero), `session_user_load_deactivates_station`, `session_stop_station_emits_phase_none_once`, `session_on_shutdown_none_without_episode`.
- [ ] **Step 2:** `cargo test -p app session_` → falla (módulo inexistente).
- [ ] **Step 3: Implementar** `session.rs` según las firmas. Delegar en `AppleStation` convirtiendo con `From`. `play_episode`: `stop_station()` + `gate.expect_positioned(id)` + `PlayEpisode(id)`. `play_station`: `stop_station()` + `Send(Load{…})` + `RadioClicked(id)`. `on_shutdown` → `tracker.on_shutdown()`. `on_engine_event` NO se implementa aún.
- [ ] **Step 4:** `cargo test -p app` y `cargo clippy --workspace --all-targets` (sin avisos nuevos; `dead_code` en items aún sin usar: `#[allow(dead_code)] // TODO tarea 3` solo si hace falta).
- [ ] **Step 5: Commit** `feat(app): PlaybackSession — intenciones y delegación a la emisora`.

---

### Task 2: `PlaybackSession::on_engine_event`

**Files:**
- Modify: `crates/app/src/vm/session.rs`
- Test: `mod tests` de `session.rs`

**Interfaces:**
- Consumes: Tarea 1; `ProgressTracker::on_event(&mut self, &Event, Instant) -> Vec<Save>`, `ResumeGate::on_track_changed(&mut self, &str) -> Option<String>`.
- Produces: `pub fn on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot, now: Instant) -> Vec<SessionEffect>` (`p` es el estado posterior a aplicar `ev` a `PlayerVm`).

- [ ] **Step 1: Tests que fallan**: `session_episode_track_changed_orders_effects` (episodio `ep:…` esperado vía `play_episode` → `[SaveProgress?, ResumeSeek(ep), InvalidateRecent]`; ajustar a lo que devuelva realmente el tracker con ese evento, con las aserciones exactas), `session_apple_track_changed_only_invalidates_recent` (`[InvalidateRecent]`), `session_progress_events_emit_save_progress` (secuencia `Position`/`Seeked` de un episodio que haga guardar → `SaveProgress(Save{..})`), `session_station_refill_comes_before_progress_effects` (emisora activa con pocas por delante + `TrackChanged` → `FetchBatch` antes de `InvalidateRecent`), `session_end_to_end_episode_then_station` (play_episode con emisora activa → luego eventos).
- [ ] **Step 2:** `cargo test -p app session_` → fallan los nuevos.
- [ ] **Step 3: Implementar** `on_engine_event`: efectos de `AppleStation::on_engine_event` convertidos; luego un `SaveProgress` por cada `Save` del tracker; si `ev` es `TrackChanged{id,..}` → `ResumeSeek(ep)` si `gate.on_track_changed(id)` devuelve `Some(ep)`; después `InvalidateRecent`. Sin `UiCtx`, sin GTK.
- [ ] **Step 4:** `cargo test -p app` y clippy sin avisos nuevos.
- [ ] **Step 5: Commit** `feat(app): PlaybackSession — eventos del motor con progreso, resume y recientes`.

---

### Task 3: Migrar `UiCtx` a `PlaybackSession` y limpiar

**Files:**
- Modify: `crates/app/src/views/ctx.rs`
- Modify (solo si hace falta): `crates/app/src/vm/session.rs` (quitar `allow(dead_code)` temporales), `GLOSSARY.md` (añadir «Sesión de reproducción»)

**Interfaces:**
- Consumes (Tareas 1-2): `PlaybackSession`, `SessionEffect`. API pública de `UiCtx` sin cambios de firma.
- Produces: `run_effects(self: &Rc<Self>, Vec<SessionEffect>)` (sustituye al ejecutor actual de `station::Effect`).

- [ ] **Step 1:** Sustituir los campos `station`, `progress`, `resume` por `session: RefCell<PlaybackSession>`. `run_effects` ejecuta: `Send` (engine_or_toast + envío directo), `Toast`, `FetchBatch` → `request_batch`, `RequestMeta` → `request_meta`, `PhaseChanged` → `station_listeners`, `SaveProgress(save)` → `apply_save`, `ResumeSeek(ep)` → lógica actual de `resume_if_needed` (SQLite en `rt`, `Seek`), `PlayEpisode(id)` → consulta de progreso en `rt` + `engine.send(play_episode_command(..))`, `RadioClicked(id)` → `rt.spawn(radio.clicked)`, `InvalidateRecent` → `library.invalidate_recent_played()`.
- [ ] **Step 2:** `dispatch`: `player.apply(ev)`, snapshot, `session.on_engine_event(ev, snapshot, Instant::now())` (soltar borrows), `run_effects`, `listeners.notify(ev)`. `play_episode`/`play_station`: tras `engine_or_toast`, llamar a la intención y `run_effects`. `send`, `stop_station`, `start_station`, `request_batch` (usa `on_batch`), `save_progress_blocking` (usa `on_shutdown`), `on_station_change` (nombre vía `PhaseChanged`) se adaptan a `session`. Borrar `resume_if_needed` y cualquier código muerto.
- [ ] **Step 3:** `cargo build -p app`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` (sin avisos nuevos). `grep -n "StationRunner\|ProgressTracker\|ResumeGate" crates/app/src/views` debe estar vacío salvo imports estrictamente necesarios.
- [ ] **Step 4: Commit** `refactor(app): UiCtx ejecuta los efectos de PlaybackSession`.

---

## Cierre (orquestador)

Revisión de código de la rama → verificación (`cargo test --workspace`, clippy, grep) → merge local a `master` sin push → borrar worktree y `target/` → regenerar `dist/` con `packaging/make-dist.sh` → pedir prueba manual: reproducir un episodio, cerrar y reabrir para comprobar que reanuda; crear una emisora y reproducir un episodio/radio encima; ver que «Recientes» se actualiza al cambiar de pista.
