# Stations — seguimientos (diseño + plan)

Fecha: 2026-12-02 · Estado: **aprobado por el usuario** («ok me parece bien, y el resto de cosas tb») · Parte de `2026-12-02-stations-design.md`

## Intención
Cerrar los seguimientos que quedaron diferidos al implementar «Crear emisora»: que se vea que hay una emisora activa (y poder pararla), avisar si el relleno falla y que el umbral de relleno solo cuente canciones de la emisora. Las radios en directo se estudian aparte con un spike.

## Alcance (cambio pequeño)
1. **Etiqueta «Emisora: {nombre}» en la cola**, con un botón «Detener emisora» que desactiva el relleno SIN tocar la cola ni lo que suena. Solo visible con emisora activa.
2. **Toast de fallo de relleno**: «No se pudo ampliar la emisora», una sola vez por racha de fallos (se rearma cuando un lote llega bien).
3. **Umbral solo con canciones de la emisora**: «canciones por delante» = ids de la cola posteriores a la actual que están en `fed`; lo que el usuario añade a la cola no cuenta.
4. **Radios en directo** (Apple Music 1…): solo spike (tarea 4); se decide después con su informe.

Fuera de alcance: cambiar el umbral o el tamaño de lote, historial de emisoras.

## Diseño
- `StationRunner` (`vm/station.rs`): guarda `name: String` (`begin(id, name)`, `name() -> Option<&str>`); `ahead(&self, queue: &[String], current: Option<usize>) -> usize`; `note_failure(&mut self) -> bool` (true la primera vez de una racha; un `Ok` la rearma).
- `UiCtx`: todo cambio de fase pasa por métodos del ctx que avisan a un `Listeners<Option<String>>` (nombre activo o `None`); `on_station_change(f)`, `stop_station()`. `start_station(id, name)`; `Target::Station { id, name }`.
- `remaining` para `on_event`/`want_more` se calcula con `runner.ahead(...)` en vez de `remaining_after_current()`.
- Vista de la cola (`views/queue.rs`): fila bajo el título «Cola» con la etiqueta y el botón, oculta si no hay emisora.
- Textos con `tr`: «Emisora: {nombre}», «Detener emisora», «No se pudo ampliar la emisora».

## Global Constraints
- Rama `feat/stations-followups`. Un commit por tarea en español, con `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. Sin push. `crates/player` NO se modifica. No commitear `target/` ni `home-debug.txt`.
- TDD en lo puro; verificación: `cargo test --workspace` y `cargo build --workspace`.

## Review Focus
- Parar la emisora no altera la cola ni la reproducción en curso.
- Fallos repetidos de relleno → un solo toast; tras un lote correcto vuelve a avisar en el siguiente fallo.
- Cola con 12 canciones del usuario detrás de la actual → la emisora sigue pidiendo lotes (no espera a agotarlas).

## Tareas
### Tarea 1: lógica pura y cableado en `UiCtx`
Files: `crates/app/src/vm/station.rs`, `vm/actions.rs` (`Target::Station { id, name }`, `batch_step(first, outcome, notify_failure: bool)`), `views/ctx.rs`, `views/actions.rs`, `vm/recent.rs`, tests en esos módulos.
- [ ] Tests (nombres): `begin_stores_name`, `ahead_counts_only_fed_songs_after_current`, `ahead_ignores_user_added_songs`, `note_failure_true_once_per_streak_and_rearms_on_ok`, `batch_step_later_failure_toasts_once` (toast «No se pudo ampliar la emisora» solo con `notify_failure`), `stop_keeps_queue` si hay lógica pura que probar. Verlos fallar antes de implementar.
- [ ] Implementar lo descrito en Diseño (runner, `Target::Station` con nombre en `recent::target`, `UiCtx::{start_station(id, name), stop_station, on_station_change}`, cálculo de `remaining` con `ahead`). `create_station` pasa `Station.name`.
- [ ] `cargo test --workspace`, commit `feat(app): nombre de emisora, umbral solo con canciones de la emisora y aviso de fallo`.

### Tarea 2: etiqueta y botón en la cola
Files: `crates/app/src/views/queue.rs`.
- [ ] Fila (`gtk::Box` horizontal) bajo el título «Cola» con `gtk::Label` («Emisora: {nombre}», elipsis) y `gtk::Button` plano «Detener emisora» (`process-stop-symbolic`, tooltip igual) que llama a `ctx.stop_station()`. Se muestra/oculta con `ctx.on_station_change`. Estado inicial oculto.
- [ ] `cargo build --workspace` y `cargo test --workspace`; si hay display, comprobar visualmente (si no, decirlo).
- [ ] Commit `feat(app): etiqueta «Emisora» y botón para detenerla en la cola`.

### Tarea 3: cierre
- [ ] Actualizar `docs/plans/2026-12-02-stations-manual-checklist.md` (casillas: etiqueta aparece/desaparece, «Detener emisora» no corta la música ni toca la cola, toast único al fallar el relleno sin red, añadir 12 canciones a la cola no frena el relleno) y marcar en `2026-12-02-stations-design.md` los seguimientos 1–3 como hechos. Commit `docs: checklist de seguimientos de stations`.

### Tarea 4: spike de radios en directo (rama aparte, descartable)
Se lanza tras fusionar las tareas 1–3. Informe en `docs/plans/2026-12-02-live-radio-findings.md`: ¿`/catalog/{sf}/stations?filter[featured]=apple-music-live-radio` da streams reproducibles (HLS/DRM) con el pipeline actual (webPlayback / assets)? ¿Qué falta en el motor?
