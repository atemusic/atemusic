# Acciones de reproducción — plan de implementación

Diseño: `2026-11-22-play-actions-design.md`. Restricciones globales: `2026-11-22-phase3b-ui-plan.md`
(nunca bloquear el hilo de GTK, listas virtualizadas, `tr()` en todo texto).

## Tarea 1 — Motor: `Command::PlayNextMany(Vec<TrackId>)`
- Test primero (`crates/player/tests/engine.rs`): inserta en orden tras la actual con un solo
  `QueueChanged`; con nada sonando carga y reproduce; durante la ventana gapless se respeta.
- `worker.rs`: `queue.insert_many_at(at, ids)`; si `cur` es `None` → equivale a `Load{start:0}`.
- `PlayNext(id)` se mantiene.

## Tarea 2 — `vm/actions.rs` (puro, con tests)
- `Target`: `Song(Song)`, `Album{id,..}`, `Playlist{id,..}`; `SongSource` para la lista de origen.
- Funciones puras: `double_click(target, list, index) -> Plan`, `menu_items(target)`,
  `command(action, ids, queue_empty) -> Command` (Enqueue con cola vacía → `Load`),
  `toast_added(n)`, descarte de no reproducibles, preferencia por `catalog_id`.
- Un test por fila de la tabla del diseño.

## Tarea 3 — `views/actions.rs`
- `attach_menu(widget, ctx, get_target)`: `GestureClick` botón 2 + `GestureLongPress` → `PopoverMenu`.
- `menu_button(ctx, get_target)` para «…».
- `resolve_songs(ctx, target)`: canciones de álbum/playlist vía `Library` en tokio, entrega en GTK.
- `run(ctx, Action, Target)`: toasts de confirmación y de error.
- Doble clic: `ListView::activate` con `single_click_activate(false)` / `GridView` idem.

## Tarea 4 — Migrar vistas
Búsqueda, biblioteca (playlists, álbumes, canciones), fichas (`song_list`), «Mis playlists»
de la barra lateral; eliminar menús y lógica duplicada (`TrackAction`, `track_command`…).

## Verificación
`cargo test --workspace`, `cargo test -p player --test engine` ×3, clippy sin avisos nuevos,
`cargo build --release -p app`, `timeout 5 ./target/release/atemusic --no-keyring`.
