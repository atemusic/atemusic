# Glosario de atemusic

Términos del dominio. Úsalos igual en código, tests y docs.

## Emisora Apple («Crear emisora»)

Radio de «siguientes canciones» generada por Apple Music a partir de una canción o un artista.
La app pide lotes (`next_tracks`) y los añade a la cola del motor mientras la emisora está activa.
En código: `StationRunner`, `Action::CreateStation`, `Action::PlayStation`, `UiCtx::create_station`,
`UiCtx::start_station`. El módulo que la gobierna se llama **`AppleStation`** (ver
`docs/plans/2026-12-02-apple-station-design.md`).

Fases: *inactiva* (Idle), *arrancando* (Starting: primer lote pedido o aplicado, aún sin reflejarse
en la cola del motor) y *activa* (Active).

## Radio por internet

Emisoras de streaming en directo (radio-browser, URL propia). En código: `radio::Station`,
`play_station`, `play_station_entry`, `vm::radio`, `views/radio.rs`. **No** tiene relación con la
emisora Apple, aunque ambas usen la palabra «station» en el código.

## Lote (batch)

Resultado de una petición `next_tracks` de una emisora Apple. El *primer lote* sustituye la cola
(`Load`); los siguientes se añaden (`Enqueue`), o recargan la cola si el motor quedó parado al final.

## Umbral de relleno

`REFILL_THRESHOLD` (3): cuando quedan ≤ 3 canciones de la emisora por delante de la actual, se pide
otro lote.

## Sesión de reproducción

`vm::session::PlaybackSession`: coordina la emisora Apple, el progreso de podcasts y el resume de
episodios. Pura (sin GTK): cada entrada devuelve `SessionEffect` como valores y `UiCtx` los ejecuta
en orden.

## Lista navegable

`vm::browse::BrowseList`: lógica común de las páginas Radio y Podcasts (campo de búsqueda + rejilla).
Pura (sin GTK): decide el modo según la consulta (por defecto o resultados), emite tickets para
descartar respuestas obsoletas, decide el debounce y convierte el resultado en `Shown` (qué mostrar,
texto de vacío, toast de error). Las páginas ejecutan el timer, las cargas y pintan la rejilla.
