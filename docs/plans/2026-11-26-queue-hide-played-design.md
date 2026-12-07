# Cola: ocultar los temas ya sonados — diseño

## Intención
En el panel «Cola» solo debe verse lo que suena y lo que viene después. Cuando un tema acaba
desaparece de la lista, como en el «A continuación» de otros reproductores. Hoy se quedan todos y solo
se mueve el resaltado.

## Objetivos / no objetivos
- **Sí:** la lista visible empieza en la pista actual (fila resaltada arriba del todo) y sigue con las
  siguientes.
- **Sí:** el botón «Anterior» sigue funcionando igual. El motor (`player::engine::queue`) **no se toca**
  y conserva el historial. Al volver atrás, el tema anterior reaparece arriba como actual.
- **No:** no hay sección de «Historial» visible ni se borra nada del motor.
- **Anti-objetivo:** al avanzar de tema no hay que perder el desplazamiento ni hacer parpadear la lista
  entera si se puede evitar. Tampoco debe romperse el clic en una fila, que tiene que reproducir el tema
  pulsado y no otro desplazado.

## Approaches
- **A (elegida): ocultar en la vista.** `PlayerVm` sigue guardando la cola completa y su índice, y
  solo se muestran las filas desde la actual. Es un cambio pequeño en `crates/app` y no toca el motor.
- **B: eliminar del motor.** Se quitan las entradas al terminar. Así «Anterior» pierde el historial,
  y habría que mantener otra pila de historial o solo reiniciar la pista. Se descarta.

## Diseño
- **Inicio visible:** `start = index.unwrap_or(0)`. Sin pista actual (cola recién cargada sin
  reproducir) se muestra todo. Tras `EndOfQueue` el índice se queda en la última y se ve solo esa fila,
  como actual. Es lo esperable.
- `PlayerVm::queue_rows()` devuelve las filas `start..len`. Cada `QueueRow` conserva su `index`
  **absoluto** en la cola.
- **Posición mostrada ≠ índice de cola.** Todo lo que hoy usa la posición en el `ListStore` como índice
  pasa a usar `row.index`:
  - `meta_row_updates` y `current_row_updates` (`crates/app/src/vm/player.rs`): construir la fila
    nueva con `row_for(r.index)` y comparar `current` con `self.index == Some(r.index)`.
  - El clic de la vista (`list.connect_activate` en `crates/app/src/views/queue.rs`): leer el `index`
    de la fila en `pos` y llamar a `play_at(row.index)`.
- **Cambio de pista (`TrackChanged`/`EndOfQueue`) en la vista.** Si la nueva pista ya está entre las
  filas mostradas, se quitan solo las filas anteriores a ella con `store.splice(0, n, &[])` y luego se
  aplica `current_row_updates`. Así se conserva el desplazamiento. En cualquier otro caso (se retrocede
  o se salta fuera de lo mostrado) se usa `refresh()` completo. La decisión la toma una función pura del
  VM, que se puede testear, y la vista solo la ejecuta.
- `QueueChanged` sigue haciendo `refresh()`.
- El mensaje «La cola está vacía» depende de que haya filas visibles, igual que ahora.

## Queda al implementador
El nombre y la forma exacta de la función de decisión (p. ej. `fn rows_to_trim(&self, shown) -> Option<usize>`,
donde `None` significa refrescar).

## Tests (unitarios en `crates/app/tests/player_vm.rs`)
- Cola a,b,c con índice 1 → `queue_rows()` da b,c con `index` 1 y 2, y b es la actual.
- Sin índice → se muestran las 3.
- `play_at` con el `index` de una fila visible → `Load { start: index }`.
- `meta_row_updates` / `current_row_updates` usan el índice absoluto cuando la lista mostrada no
  empieza en 0.
- Decisión de recorte: avanzar de 1 a 2 recorta 1 fila; retroceder de 2 a 1 pide refresco.
- Ajustar los tests existentes que asumían ver la cola entera con índice > 0.
