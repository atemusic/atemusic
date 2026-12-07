# atemusic — «Crear emisora» y stations

Fecha: 2026-12-02 · Estado: **implementado en la rama feat/stations; pendiente de prueba manual** · Base: `2026-12-02-stations-findings.md` (spike verificado con la cuenta real)

## Intención
El usuario quiere lo que ofrece Apple Music con «Crear emisora»: elegir una canción (o artista) y que suene una radio de temas similares que se va rellenando sola, usando la station que genera Apple. Además, las stations que hoy se ocultan en la Home y en «Recientes» deben mostrarse y poder reproducirse.

## Objetivos
- Entrada **«Crear emisora»** en el menú contextual de canciones y artistas (y de álbumes, ver abajo).
- Al elegirla, la cola se **sustituye** por la emisora y empieza a sonar; la cola se rellena sola mientras dure.
- Las stations de Home y de «Recientes» aparecen como tarjetas; doble clic arranca la misma emisora.

## Fuera de alcance
- Radios en directo de Apple (Apple Music 1, Hits…): son otro mecanismo (`isLive`, `kind=streaming`); no se prueban ni se muestran.
- Guardar emisoras, «me gusta/no me gusta», historial propio de la emisora.
- Cuentas sin suscripción y sesiones muy largas (no probadas en el spike).

## Hechos que condicionan el diseño (spike)
- Canción → `GET /catalog/{sf}/songs/{id}/station` → `ra.{songId}`. Artista → `/artists/{id}/station` → `ra.{artistId}`. Álbum → **400** (no tiene relationship `station`).
- `POST /me/stations/next-tracks/{ra.id}` → 200 sin body ni cabeceras extra; **2 canciones por llamada**, ids de catálogo normales, sin repetidas, reproducibles. El estado de la emisora vive en el servidor (no se envía historial).
- Las stations de Home/Recientes (`artistOnly`, `user`, `discovery`, `artistSeeded`) funcionan igual con `next-tracks`.
- API interna, no documentada: puede cambiar o dar 403.

## Enfoques considerados
- **A. Gestor de emisora en `app` (elegido).** Escucha los eventos del motor y, cuando quedan pocas canciones, pide un lote y lo añade con `Enqueue`. `player` no cambia.
- B. Fuente de cola dentro del motor. Descartado: acopla `player` a Apple y toca gapless y precarga.
- C. Pedir muchos lotes de golpe. Descartado: la emisora termina y avanza el estado del servidor sin que se escuchen las canciones.

## Diseño

### `am-api`
- Modelo `Station { id, name, kind, artwork }` y parser de `stations`.
- `Song`/`Artist`: obtener la station (`station_of_song(sf, id)`, `station_of_artist(sf, id)`), vía `/…/station`.
- `next_tracks(station_id) -> Vec<Song>` (`POST /me/stations/next-tracks/{id}`, sin body).
- `RecentItem` y `HomeSection` dejan de descartar `stations` y las exponen.
- Cliente: soporte de POST sin body con la misma gestión de errores/refresco de token que el resto (el spike añadió `raw_request`; se reutiliza solo lo necesario, la sonda se descarta).
- Se añade a la API tipada `MusicApi` y a su doble de tests.

### `app` — gestor de emisora (`vm/station.rs`, puro y con tests)
- Estado: `Option<ActiveStation { id, in_flight: bool }>`.
- **Arranque** (`start(station_id)`): pide un primer lote; envía `Load { queue, start: 0 }`; marca la emisora activa.
- **Relleno**: al recibir `TrackChanged`, si la emisora está activa y las canciones restantes en la cola son **≤ 3** y no hay petición en curso, pide un lote y envía `Enqueue`. Como el lote es de 2, el umbral garantiza que la cola nunca se vacíe con una latencia normal.
- **Desactivación automática** cuando la cola deja de ser la de la emisora: un `Load`/`LoadAt` que no viene del gestor, o `Stop`. Añadir a la cola o «Reproducir a continuación» **no** la desactiva (las canciones del usuario se mezclan y no cuentan para el umbral de relleno de la emisora).
- Reglas de errores: un fallo de red en el relleno se reintenta una vez; si persiste, toast «No se pudo ampliar la emisora» y la emisora sigue activa (reintenta en el siguiente `TrackChanged`). Si el primer lote falla, toast de error y no se toca la cola actual.
- Los lotes se piden **fuera del hilo de GTK**, igual que `Library` en las acciones existentes. Los ids repetidos respecto a lo ya en cola se filtran.
- Las canciones se registran en la caché de metadatos (`library`) con sus atributos, como ya hace el resto de listas.

### `app` — interfaz
- `Action::CreateStation` en `vm/actions.rs` («Crear emisora»), para `Target::Song` y artista. Para `Target::Album`: station de la **primera canción** del álbum (decisión del diseñador; el usuario puede pedir la del artista). Si no se obtiene station, la entrada no se muestra o avisa con toast.
- Stations en Home/Recientes: tarjeta con arte y nombre; doble clic y menú → `station.start(id)`.
- Mientras una emisora está activa, la cola lo indica con una etiqueta discreta («Emisora: …»), sin controles nuevos.
- Textos en español vía `tr`.

### Pruebas
- `am-api`: fixtures JSON del spike (recortados, sin datos personales) para el parser de `stations` y `next-tracks`.
- `app`: tests del gestor con motor y API simulados: arranque, umbral de relleno, desactivación, no duplicados, fallos.
- Manual (checklist `…-stations-manual-checklist.md`): crear emisora desde canción y artista, 30+ minutos continuos sin que se acabe, desactivación al lanzar un álbum, stations de Home.

## Riesgos
- Endpoint interno que puede cambiar o dar 403 (se trata como `NotSupported`: toast y sin emisora).
- Lotes de 2 implican muchas llamadas; el umbral de 3 asume latencia normal.
- Cada `next-tracks` avanza la emisora en el servidor; las `ra.u-…`/`ra.q-…` son personales de la cuenta.

## Decisiones tomadas por el diseñador (a revisar)
- Umbral de relleno = 3; reintento único en fallo.
- Álbum → station de su primera canción.
- Añadir a cola no desactiva la emisora.
- Sin radios en directo en esta versión. Radios en directo: en estudio (spike).
- ✔ 2026-12-02 — Los fallos de relleno avisan con un toast «No se pudo ampliar la emisora», una sola vez por racha (se rearma cuando un lote llega bien). Antes eran silenciosos.
- ✔ 2026-12-02 — La etiqueta «Emisora: …» en la cola se muestra con el botón «Detener emisora» (no toca la cola ni la reproducción). Antes estaba diferida.
- ✔ 2026-12-02 — El umbral de relleno solo cuenta canciones de la emisora; las que añade el usuario a la cola no cuentan. Antes era una limitación conocida.
