# atemusic — Acciones de reproducción (doble clic y menú contextual)

Fecha: 2026-11-22 · Estado: **aprobado por el usuario**

## Intención
El usuario quiere controlar la cola como en un reproductor de escritorio: con doble clic reproduce de inmediato sustituyendo la cola, y con el botón derecho añade a la cola, a continuación o al final. Debe funcionar igual para canciones, álbumes enteros y playlists.

## Comportamiento

| Gesto | Sobre | Efecto |
|---|---|---|
| Doble clic | Álbum o playlist (búsqueda, biblioteca, «Mis playlists») | Sustituye la cola por todas sus canciones y reproduce desde la primera. |
| Doble clic | Canción dentro de un álbum, una playlist o la lista de canciones de la biblioteca | Sustituye la cola por esa lista y empieza en esa canción. *(Decisión del orquestador.)* |
| Doble clic | Canción en los resultados de búsqueda | Sustituye la cola solo por esa canción. *(Decisión del orquestador.)* |
| Clic simple | Álbum o playlist | Abre su ficha (como ahora). |
| Clic simple | Canción | Solo la selecciona; ya no la reproduce. *(Decisión del orquestador.)* |
| Clic derecho (y pulsación larga) | Canción, álbum o playlist | Menú: «Reproducir a continuación», «Añadir al final de la cola», «Añadir a la biblioteca» y «Añadir a playlist…». |
| Botón «…» de la fila | Canción, álbum o playlist | El mismo menú. |

- «Reproducir a continuación» inserta los elementos **en orden** justo después de la canción actual. Un álbum o una playlist entra entero. Si no hay nada sonando, equivale a reproducir.
- «Añadir al final de la cola» los añade al final. Si la cola está vacía, empieza a reproducir.
- Para un álbum o una playlist, las canciones se obtienen con `Library` (`album`, `playlist`, `library_album` y `library_playlist`) **fuera del hilo de GTK**. Se usan los `catalog_id` si existen y se descartan las canciones no reproducibles.
- Hay un toast de confirmación («N canciones añadidas a la cola») y un toast de error si falla la carga.

## Cambios
- **Motor (`player`):** `Command::PlayNextMany(Vec<TrackId>)`, que inserta en bloque tras la pista actual y emite un solo `QueueChanged`. `PlayNext(id)` se mantiene; `Enqueue(Vec)` ya existe.
- **App:**
  - un módulo único de acciones, `vm/actions.rs` (puro y con tests) más `views/actions.rs` (menú y gestos), que usan todas las listas;
  - el doble clic con `ListView::activate` o un `GestureClick` con `n_press == 2`;
  - el menú contextual con `GestureClick` del botón secundario y `GestureLongPress`, mostrando un `PopoverMenu`.
- **MPRIS:** sin cambios. El trackid usa el `qid`, que ya es estable.

## Fuera de alcance
Selección múltiple, arrastrar elementos a la cola y modo aleatorio.
