# Módulo `AppleStation` — diseño

Fecha: 2026-12-02. Origen: revisión `improve-codebase-architecture`, candidato 1 («Deepen the
Apple-station session»). Vocabulario: **módulo**, **interfaz**, **profundidad**, **seam**,
**adaptador**, **apalancamiento**, **localidad**. Términos del dominio en `GLOSSARY.md`.

## Problema

«Una emisora activa mantiene la cola rellena» se entiende hoy leyendo cuatro sitios:
`views/ctx.rs` (`dispatch`, `create_station`/`start_station`, `request_batch`, `on_station_batch`,
`send`, `notify_station`, `deactivate_station`), `vm/station.rs` (`StationRunner`,
`refill_command`, `deactivates_station`), y `vm/actions.rs` (`batch_step`, `BatchStep`).

- `batch_step` y `refill_command` son **shallow**: borrarlos solo mueve su lógica al llamador.
- Los bugs de secuencia viven en `UiCtx`, que necesita un `Shell` GTK: sin tests.
- El cambio de fase se anuncia a mano en 4 sitios (`deactivate_station`, `dispatch`,
  `on_station_batch`, `start_station`); olvidar uno deja la etiqueta de la cola obsoleta.
- «Canciones por delante» se calcula en dos sitios (`dispatch`, `on_station_batch`).
- «Una carga desactiva la emisora» se aplica en `send` pero a mano en `play_episode` y `play_station`.

## Objetivos / no-objetivos

- **Objetivo:** un módulo (`AppleStation`) que concentre runner, política de lote, refill,
  desactivación y anuncio de fase, probado a través de su interfaz sin GTK.
- **No-objetivos:** funciones nuevas; cambiar textos de aviso; tocar progreso/resume/metadatos de
  `UiCtx` (candidato 2); renombrar el código de radio por internet.
- **Comportamiento observable idéntico.**

## Decisiones (acordadas con el usuario)

1. **Alcance:** runner + `batch_step` (avisos) + `refill_command` + `deactivates_station` +
   «por delante» + anuncio de fase. Resto de `UiCtx` fuera.
2. **Forma:** efectos como valores. El módulo es puro; recibe eventos, resultados de lote y un
   snapshot del player, y devuelve una lista de efectos que `UiCtx` ejecuta. Sin fakes: los tests
   comparan valores.
3. **Ubicación:** se amplía `vm/station.rs`; `StationRunner` pasa a ser interno.
4. **Nombres:** módulo `AppleStation`; se crea `GLOSSARY.md` («Emisora Apple» vs «Radio por
   internet»). No se renombra el código de radio.
5. **Tests:** se escriben contra la interfaz nueva; los tests de piezas internas se migran o se
   eliminan (sin duplicar). Se añade un test de la secuencia completa: primer lote → `Load` → fase
   activa → umbral bajo → `Enqueue` → recarga al quedar parado al final.
6. **Efectos:** `Send(Command)` (directo al motor, sin desactivar), `Toast(String)`,
   `FetchBatch(BatchRequest)`, `RequestMeta(Vec<String>)`, `PhaseChanged(Option<String>)`.
   El «otro lote tras `Enqueue`» (`want_more`) es interno y produce un segundo `FetchBatch` en la
   misma lista. `PhaseChanged` se emite en cada cambio de emisora activa, incluido `begin`.
7. **Snapshot del player:** `PlayerSnapshot { queue: &[String], current: Option<usize>,
   stopped_at_end: bool }`, construido por `UiCtx` desde `PlayerVm`. El módulo no depende de `PlayerVm`.
8. **Invariante de carga:** entrada única `on_user_command(&Command)` + `stop()`. `play_station`
   envía su `Load` por `ctx.send` (desactiva solo); `play_episode` conserva una llamada explícita a
   `stop_station()` (envía desde un hilo bloqueante). `deactivates_station` pasa a privado.
9. **Identidad del lote:** `BatchRequest { station_id, first }` opaco; `UiCtx` lo devuelve tal
   cual en `on_batch(request, resultado)`. `first` no se deduce de la fase (un `TrackChanged`
   durante `Starting` con `fed` relleno puede pedir un lote no-primero). El reintento lo resuelve
   el módulo emitiendo otro `FetchBatch`; el filtro «lote de una emisora que ya no es la actual» es interno.

## Interfaz objetivo (esbozo, lo concreta el plan)

```rust
pub struct AppleStation { /* StationRunner interno */ }
pub struct PlayerSnapshot<'a> { pub queue: &'a [String], pub current: Option<usize>, pub stopped_at_end: bool }
pub struct BatchRequest { pub station_id: String, pub first: bool }
pub enum Effect { Send(Command), Toast(String), FetchBatch(BatchRequest), RequestMeta(Vec<String>), PhaseChanged(Option<String>) }

impl AppleStation {
    pub fn begin(&mut self, station_id: &str, name: &str) -> Vec<Effect>;
    pub fn on_engine_event(&mut self, ev: &Event, p: PlayerSnapshot) -> Vec<Effect>;
    pub fn on_batch(&mut self, req: BatchRequest, res: Result<Vec<Song>, String>, p: PlayerSnapshot) -> Vec<Effect>;
    pub fn on_user_command(&mut self, cmd: &Command) -> Vec<Effect>;
    pub fn stop(&mut self) -> Vec<Effect>;
    pub fn name(&self) -> Option<&str>;
}
```

## Restricciones

- Comportamiento idéntico; textos de aviso sin cambios; `cargo test --workspace` y clippy en verde
  antes y después.
- El engine se envía directo (`Send`): la carga de la propia emisora no debe desactivarla.
- Un fallo del primer lote no toca la cola actual.
- Flujo de trabajo: tareas en sesión nueva con Haiku/Sonnet; al fusionar, borrar `target/` del worktree.
