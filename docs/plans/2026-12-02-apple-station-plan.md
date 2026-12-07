# AppleStation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Concentrar la lógica de la emisora Apple en un módulo `AppleStation` (efectos como valores), probado sin GTK, y dejar `UiCtx` como ejecutor de efectos.

**Architecture:** Se amplía `crates/app/src/vm/station.rs` con `AppleStation`, que envuelve el `StationRunner` existente (privado al final) y absorbe `batch_step`, `refill_command`, `deactivates_station`, «por delante» y el anuncio de fase. Cada llamada devuelve `Vec<Effect>`; `UiCtx` ejecuta los efectos. Las tareas 1-2 añaden el módulo sin tocar a los llamadores; la 3 migra `UiCtx`; la 4 limpia.

**Tech Stack:** Rust (workspace), crate `app` (`cargo test -p app`), `player::engine::{Command, Event}`, `am_api::Song`.

**Spec:** `docs/plans/2026-12-02-apple-station-design.md` (leer entero antes de empezar; decisiones 1-9 son vinculantes). Términos en `GLOSSARY.md`.

## Global Constraints

- Comportamiento observable idéntico; **textos de aviso sin cambios** (`tr("Emisora iniciada")`, `tr("No se pudo iniciar la emisora")`, `tr("No se pudo ampliar la emisora")`, `no_station_songs_message()`).
- `REFILL_THRESHOLD` = 3. Reintento: una vez por lote; un fallo del primer lote no toca la cola actual.
- El efecto `Send` va **directo** al motor (la carga de la propia emisora no debe desactivarla).
- Orden de efectos en `on_batch`: `PhaseChanged` (si quedó inactiva) → `Send` → `RequestMeta` → `Toast` → `FetchBatch` de relleno (igual que hoy en `ctx.rs:375-421`).
- `cargo test --workspace` y `cargo clippy --workspace --all-targets` limpios antes y después de cada tarea. Commits en español, estilo `feat(app): …` / `refactor(app): …`.
- No renombrar el código de radio por internet. No tocar progreso/resume/metadatos de `UiCtx`.
- Trabajo en rama/worktree `feat/apple-station`; al fusionar, borrar `target/` del worktree (y el worktree).

## Review Focus

- `TrackChanged` durante `Starting` con `fed` ya relleno pide un lote **no primero** (`first:false`) aunque la fase sea `Starting` → test en Tarea 2.
- Empezar una emisora nueva mientras otra tiene un lote en vuelo: el resultado de la anterior se ignora → test en Tarea 1.
- Lote que llega tras `stop()`/desactivación se ignora y no emite efectos → test en Tarea 1.
- Fallo del primer lote: ningún `Send`, aviso «No se pudo iniciar la emisora» y `PhaseChanged(None)` → test en Tarea 1.
- Canciones añadidas por el usuario no cuentan como «por delante» (no disparan relleno antes de tiempo) → test en Tarea 2.

---

### Task 1: `AppleStation` — arranque y lotes

**Files:**
- Modify: `crates/app/src/vm/station.rs` (añadir tipos y `impl AppleStation`; no borrar nada aún)
- Test: mismo fichero, `mod tests` (tests nuevos con prefijo `apple_`)

**Interfaces:**
- Produces (todo `pub`, en `vm::station`):
  - `pub struct PlayerSnapshot<'a> { pub queue: &'a [String], pub current: Option<usize>, pub stopped_at_end: bool }`
  - `#[derive(Debug, Clone, PartialEq)] pub struct BatchRequest { pub station_id: String, pub first: bool }`
  - `#[derive(Debug, Clone, PartialEq)] pub enum Effect { Send(Command), Toast(String), FetchBatch(BatchRequest), RequestMeta(Vec<String>), PhaseChanged(Option<String>) }`
  - `#[derive(Debug, Default)] pub struct AppleStation { /* StationRunner */ }`
  - `AppleStation::new() -> Self`, `begin(&mut self, station_id: &str, name: &str) -> Vec<Effect>`, `on_batch(&mut self, req: BatchRequest, res: Result<Vec<Song>, String>, p: PlayerSnapshot) -> Vec<Effect>`, `name(&self) -> Option<&str>`
- Consumes: `StationRunner`, `BatchOutcome`, `refill_command` (mismo fichero); los textos de aviso de `vm::actions` (`batch_step` sigue existiendo: reutilizarlo internamente en esta tarea para no duplicar la política; se inlinea en la Tarea 4).

- [ ] **Step 1: Escribir tests que fallan** (en `mod tests`, usando los helpers existentes `song`, `songs`, `ids`; añadir helper `snap(queue, current, stopped_at_end)`):
  - `apple_begin_emits_phase_and_first_fetch`: `begin("s1","Mi emisora")` == `[PhaseChanged(Some("Mi emisora")), FetchBatch(BatchRequest{station_id:"s1", first:true})]` y `name()==Some("Mi emisora")`.
  - `apple_first_batch_loads_and_requests_meta`: tras `begin`, `on_batch(req_first, Ok(songs(["a","b","c"])), snap([],None,false))` == `[Send(Load{queue:[a,b,c],start:0}), RequestMeta([a,b,c]), Toast(tr("Emisora iniciada"))]` (el `FetchBatch` de relleno no aparece: es primer lote).
  - `apple_first_batch_error_retries_once_then_fails`: primer `Err` → `[FetchBatch(req_first)]` y la emisora sigue activa; segundo `Err` → `[PhaseChanged(None), Toast(tr("No se pudo iniciar la emisora"))]`, sin `Send`; `name()==None`.
  - `apple_first_batch_empty_deactivates_with_toast`: lote sin canciones reproducibles → `[PhaseChanged(None), Toast(no_station_songs_message())]`.
  - `apple_stale_batch_is_ignored`: `begin("s1")` luego `begin("s2")`; `on_batch` con `station_id:"s1"` devuelve `[]` y no cambia el estado de `s2`.
  - `apple_batch_after_stop_is_ignored`: `begin`, `on_batch(first)`, `deactivate` interno vía el método que añade la Tarea 2 NO existe aún → usar `begin` + lote fallido doble (estado inactiva) y comprobar que un tercer `on_batch` con la misma petición devuelve `[]`.
  - `apple_later_batch_enqueues_without_duplicates`: con emisora activa (`fed` = a,b,c tras primer lote), `on_batch(first:false, Ok([c,d,e]))` y `snap([a,b,c],Some(0),false)` → contiene `Send(Enqueue([d,e]))` y `RequestMeta([d,e])`; sin duplicados.
  - `apple_later_batch_stopped_at_end_reloads`: mismo, con `snap([a,b,c],Some(2),true)` → `Send(Load{queue:[a,b,c,d,e], start:3})` y `RequestMeta([a,b,c,d,e])`; **sin** `FetchBatch` de relleno.
  - `apple_enqueue_requests_more_when_still_low`: tras un `Enqueue` con `remaining + fresh.len() <= REFILL_THRESHOLD` el último efecto es `FetchBatch(BatchRequest{station_id, first:false})`; con muchos por delante, no.
  - `apple_later_failure_toasts_once_per_streak`: dos fallos seguidos (cada uno tras su reintento) → `Toast(tr("No se pudo ampliar la emisora"))` solo la primera vez; un lote correcto rearma el aviso.
- [ ] **Step 2: Ejecutar** `cargo test -p app apple_ ` → falla por símbolos inexistentes.
- [ ] **Step 3: Implementar** los tipos y `AppleStation` en `vm/station.rs` según las firmas. `begin` hace `runner.begin` y emite `PhaseChanged(Some(name))` + `FetchBatch{first:true}`. `on_batch` sigue exactamente la secuencia de `UiCtx::on_station_batch` (`ctx.rs:375-421`): filtro por `station_id`; `runner.on_batch`; `notify_failure = !req.first && Failed && runner.note_failure()` (cortocircuito); `batch_step`; `PhaseChanged(None)` si quedó inactiva; si `step.retry` → `[FetchBatch(req)]`; si hay `send` y es `Enqueue(fresh)` → `refill_command(p.queue, fresh, p.stopped_at_end)`; `ids` = ids del comando final; `remaining = ahead(p.queue, p.current)` calculado antes; tras `Send`+`RequestMeta`+`Toast`, si fue `Enqueue` (no recarga) → `runner.want_more(remaining + ids.len())` → `FetchBatch{first:false}`.
- [ ] **Step 4: Ejecutar** `cargo test -p app apple_` y `cargo test -p app` → todo en verde (los tests antiguos siguen pasando).
- [ ] **Step 5: Commit** `feat(app): AppleStation — arranque y lotes como efectos`.

---

### Task 2: `AppleStation` — eventos del motor, órdenes del usuario y parada

**Files:**
- Modify: `crates/app/src/vm/station.rs`
- Test: mismo fichero (`mod tests`)

**Interfaces:**
- Consumes (Tarea 1): `AppleStation`, `Effect`, `BatchRequest`, `PlayerSnapshot`.
- Produces: `AppleStation::on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot) -> Vec<Effect>`, `on_user_command(&mut self, cmd: &Command) -> Vec<Effect>`, `stop(&mut self) -> Vec<Effect>`. `PlayerSnapshot` es el estado **posterior** a aplicar `ev` al player.

- [ ] **Step 1: Tests que fallan**:
  - `apple_track_changed_requests_batch_once_when_low`: emisora activa con `fed`=a..e; `TrackChanged` con `snap` donde por delante ≤ 3 → `[FetchBatch(first:false)]`; repetir mientras en vuelo → `[]`.
  - `apple_no_refill_above_threshold`: por delante > 3 → `[]`.
  - `apple_end_of_queue_requests_batch_without_threshold`: `EndOfQueue` → `[FetchBatch(first:false)]`.
  - `apple_track_changed_during_starting_requests_non_first_batch` (Review Focus): tras `begin` + primer lote aplicado (fase `Starting` porque aún no llegó `QueueChanged`), `TrackChanged` con `snap` de cola antigua → `[FetchBatch(BatchRequest{first:false,..})]`.
  - `apple_ahead_ignores_user_added_songs`: cola con ids no `fed` por delante no cuentan para el umbral.
  - `apple_stale_queue_changed_before_load_keeps_starting`: `QueueChanged` sin solape durante `Starting` → `[]` y sigue activa; con solape pasa a `Active`.
  - `apple_unrelated_queue_deactivates`: `QueueChanged` sin solape en `Active` → `[PhaseChanged(None)]`.
  - `apple_user_enqueue_keeps_station_active`: `QueueChanged` con solape más ids ajenos → `[]`.
  - `apple_user_load_deactivates_other_commands_do_not`: `on_user_command(&Command::Load{..})` y `LoadAt{..}` → `[PhaseChanged(None)]` si estaba activa; `Enqueue`, `Next`, `Seek(..)` → `[]`; sobre inactiva → `[]`.
  - `apple_stop_emits_phase_none_once`: `stop()` activa → `[PhaseChanged(None)]`; segunda vez → `[]`.
  - `apple_full_sequence`: `begin` → primer lote (`Load`) → `QueueChanged` solapado (Active) → `TrackChanged` con 3 por delante (`FetchBatch`) → lote (`Enqueue`) → motor parado al final (`snap(.., stopped_at_end:true)`) + `EndOfQueue` → lote (`Load` desde `queue.len()`); comprobar efectos paso a paso.
- [ ] **Step 2: Ejecutar** `cargo test -p app apple_` → fallan los nuevos.
- [ ] **Step 3: Implementar** los tres métodos. `on_engine_event`: `was = is_active`; `remaining = runner.ahead(p.queue, p.current)`; `runner.on_event(ev, remaining)`; efectos: `PhaseChanged(None)` si `was && !active`, luego `FetchBatch{station_id, first:false}` si el runner devolvió id (orden idéntico a `ctx.rs:284-300`). `on_user_command`: si `deactivates_station(cmd)` → `stop()`; si no `[]`. `stop`: `was = is_active`; `runner.deactivate()`; `[PhaseChanged(None)]` solo si `was`.
- [ ] **Step 4: Ejecutar** `cargo test -p app` → verde.
- [ ] **Step 5: Commit** `feat(app): AppleStation — eventos del motor, órdenes de usuario y parada`.

---

### Task 3: Migrar `UiCtx` a `AppleStation`

**Files:**
- Modify: `crates/app/src/views/ctx.rs` (campo `station`, `new`, `notify_station`, `deactivate_station`, `stop_station`, `play_episode`, `play_station`, `dispatch`, `start_station`, `request_batch`, `on_station_batch`, `send`, imports)
- Modify (solo si hace falta): `crates/app/src/vm/station.rs` (visibilidad)

**Interfaces:**
- Consumes (Tareas 1-2): `AppleStation` y sus métodos, `Effect`, `BatchRequest`, `PlayerSnapshot`.
- Produces: `UiCtx::run_effects(self: &Rc<Self>, effects: Vec<Effect>)` (privado) y `fn station_snapshot(p: &PlayerVm) -> PlayerSnapshot<'_>` (privado en `ctx.rs`; `stopped_at_end = p.state == PlaybackState::Stopped && p.remaining_after_current() == 0`). API pública de `UiCtx` (`on_station_change`, `stop_station`, `create_station`, `start_station`, `send`, `play_station`, `play_episode`) **sin cambios de firma**.

- [ ] **Step 1: Sustituir** el campo `station: RefCell<StationRunner>` por `RefCell<AppleStation>`. Implementar `run_effects`: `Send(cmd)` → `engine_or_toast()` y `engine.send(cmd)` (directo, sin `deactivate`); `Toast(t)` → `shell.toast(&t)`; `FetchBatch(req)` → `request_batch(req)`; `RequestMeta(ids)` → `request_meta(&ids)`; `PhaseChanged(n)` → `station_listeners.notify(&n)`.
- [ ] **Step 2: Reescribir** (`dispatch`: tras `player.apply(ev)`, construir snapshot, llamar `on_engine_event`, **soltar los borrows** y `run_effects`; el resto de `dispatch` —progreso, resume, recientes, listeners— no cambia). `start_station`: comprobar engine, `begin`, `run_effects`. `request_batch(req: BatchRequest)`: misma red que hoy (`library.next_tracks`), y al volver llama `on_batch(req, res, snapshot)` y `run_effects`. `send`: tras `engine_or_toast`, `station.on_user_command(&cmd)` + `run_effects` en vez de `deactivates_station`. `stop_station` y `play_episode`: `station.stop()` + `run_effects`. `play_station`: enviar su `Load` por `self.send(...)` (desactiva solo) en lugar de `deactivate_station()` + `engine.send`. Borrar `notify_station`, `deactivate_station` y `on_station_batch`.
- [ ] **Step 3: Verificar** `cargo build -p app` y `cargo test --workspace`, `cargo clippy --workspace --all-targets` limpios. Buscar con grep que ningún sitio de `views/` sigue usando `StationRunner`, `refill_command`, `deactivates_station`, `BatchOutcome` ni `batch_step`.
- [ ] **Step 4: Commit** `refactor(app): UiCtx ejecuta los efectos de AppleStation`.

---

### Task 4: Limpieza y migración de tests

**Files:**
- Modify: `crates/app/src/vm/station.rs` (visibilidad; borrar tests redundantes)
- Modify: `crates/app/src/vm/actions.rs` (inlinear `batch_step`/`BatchStep` en `AppleStation::on_batch`; borrar sus tests, mantener los mensajes `no_station_*`)
- Modify: `docs/plans/2026-12-02-apple-station-design.md`, `GLOSSARY.md` (si cambia algo)

**Interfaces:**
- Consumes: `AppleStation`. Produces: `StationRunner`, `BatchOutcome`, `refill_command`, `deactivates_station`, `REFILL_THRESHOLD` privados (`pub(super)` solo si algún test externo lo exige); desaparece `BatchStep`/`batch_step` de `vm::actions`.

- [ ] **Step 1:** Inlinear la política de `batch_step` dentro de `on_batch` (misma tabla: `Load`→envía+«Emisora iniciada»; `Enqueue`→envía; `Retry`→reintento; `Empty` primero→`no_station_songs_message()`; `Failed` primero→«No se pudo iniciar la emisora»; `Failed` posterior con `notify_failure`→«No se pudo ampliar la emisora»; resto vacío) y borrar `batch_step`, `BatchStep` y sus tests en `vm/actions.rs` (`actions.rs:163-191`, tests ~`434-466`).
- [ ] **Step 2:** Hacer privados los símbolos listados. Borrar de `mod tests` los tests antiguos de piezas internas cuyo comportamiento ya cubre un test `apple_*`: `only_loads_deactivate_station`, `end_of_queue_requests_batch_once`, `enqueue_when_playing`, `load_from_old_len_when_stopped_at_end`, `first_batch_loads_and_starts_station`, `refill_requested_when_remaining_at_or_below_threshold`, `no_refill_above_threshold_or_while_in_flight`, `later_batches_enqueue_without_duplicates`, `stale_queue_changed_before_load_does_not_deactivate`, `queue_replaced_by_unrelated_ids_deactivates`, `user_enqueue_keeps_station_active`, `error_retries_once_then_fails_and_allows_next_track_retry`, `batch_without_playable_songs_is_empty`, `want_more_after_enqueue_when_still_low`, `begin_stores_name`, `ahead_counts_only_fed_songs_after_current`, `ahead_ignores_user_added_songs`, `note_failure_true_once_per_streak_and_rearms_on_ok`. Conservar `station_label_only_when_active`. Si alguno cubre algo que ningún `apple_*` cubre, **migrarlo** (no borrarlo) reescrito contra `AppleStation`.
- [ ] **Step 3: Verificar** `cargo test --workspace` y `cargo clippy --workspace --all-targets` limpios; `grep -rn "batch_step\|BatchStep\|refill_command\|deactivates_station" crates/app/src` solo encuentra el uso interno de `station.rs`.
- [ ] **Step 4: Commit** `refactor(app): AppleStation oculta runner, política de lote y refill`.

---

## Cierre (orquestador)

`requesting-code-review` → `verification-before-completion` → `finishing-a-development-branch`: merge local a `master` sin push, borrar `target/` del worktree, regenerar el tarball de `dist/` (el usuario prueba con el binario instalado), y pedir prueba manual: crear una emisora, saltar hasta el final de la cola, pulsar «Detener» y reproducir otra cosa mientras hay emisora activa.

## Auto-revisión

- Cobertura del diseño: decisiones 1-9 → Tareas 1-2 (módulo, efectos, snapshot, `BatchRequest`, `on_user_command`/`stop`), 3 (UiCtx, `play_station` por `send`, `play_episode` con `stop`), 4 (privados, tests migrados, `GLOSSARY.md`).
- Tipos coherentes entre tareas: `AppleStation`, `Effect`, `BatchRequest { station_id, first }`, `PlayerSnapshot { queue, current, stopped_at_end }`.
- Proporción: plan de ~4 tareas secuenciales (cada una depende de la anterior); sin código de cuerpo salvo firmas y aserciones.
