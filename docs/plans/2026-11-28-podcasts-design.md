# Podcasts (y base de audio normal en el motor) — diseño

Fecha: 2026-11-28 · Estado: borrador para aprobación

## Intención
El usuario escucha podcasts en Apple Podcasts y quiere hacerlo también en atemusic. Su uso real
(palabras suyas): «voy primero al programa que quiero, de ahí filtro por no escuchados y escucho
directamente; no los descargo». La sección debe recordar a Apple Podcasts: ficha del programa con
carátula y lista de episodios.

Este documento cubre dos de las tres piezas acordadas:
1. **Base común:** que el motor reproduzca audio normal (MP3/AAC sin cifrar) desde una URL.
2. **Podcasts.**
3. *(Más adelante, diseño aparte)* **Radios online**: búsqueda en radio-browser.info y alta por URL.
   La base se diseña pensando en ellas (flujo sin duración), pero no se implementan aquí.

## Objetivos
- Entrada «Podcasts» en la barra lateral con una cuadrícula de los programas suscritos.
- Buscar programas en el directorio de Apple (iTunes Search API, pública y sin token) y suscribirse.
- Ficha del programa: carátula, título, autor, descripción, botón Suscribirse / Suscrito y lista de
  episodios, del más nuevo al más antiguo, con un filtro **Todos / No escuchados**. Por defecto se
  muestra «No escuchados».
- Al pulsar un episodio suena **por streaming** en la barra de reproducción de siempre, con avance y
  retroceso, volumen, controles MPRIS y panel de cola.
- **Continuación:** reproducir un episodio carga solo ese episodio en la cola, por petición del
  usuario del 2026-11-29 («si quiero más, ya los añadiré»). Al terminar, se para. Añadir más a mano
  llegará en el futuro con «Añadir a la cola», si el usuario lo pide.
- **Estado por episodio:** la app recuerda la posición y retoma desde ahí. Un episodio cuenta como
  escuchado al llegar casi al final. Se puede marcar como escuchado o no escuchado a mano con el clic
  derecho. Los empezados muestran «quedan N min».

## No objetivos (v1)
- Sincronizar con Apple Podcasts (suscripciones o posiciones). El usuario no lo necesita.
- Descargas y escucha sin conexión.
- Lista global de «episodios nuevos» de todas las suscripciones, «A continuación» al estilo Apple y
  notificaciones.
- iVoox: no tiene API pública. Sus programas suelen estar también en el directorio de Apple.
- Reproducir podcasts sin sesión de Apple Music o sin CDM (hoy el motor solo existe con ambos; ver
  «Restricciones»).

## Anti-objetivos
- Romper o degradar la reproducción de Apple Music: el gapless, el avance y retroceso, la precarga y la
  renovación de licencias deben seguir igual. Las pruebas actuales del motor siguen pasando.
- Meter GStreamer u otra dependencia pesada. Se amplía symphonia, que ya está en el proyecto.
- Perder suscripciones o progreso porque se recree la caché.
- Descargar el episodio entero en memoria antes de que suene (episodios de 1–3 h).

## Restricciones
- Todo en Rust. Objetivos de RAM del diseño general: nuestro código sin el CDM ≤ 30 MiB.
- El motor (`crates/player`) es segmentado: `TrackSource::prepare` devuelve un `PreparedTrack` con
  `init: fmp4::InitInfo` y `segment_durations`; `segment_timed` devuelve frames AAC ya descifrados;
  el worker decodifica con `decode::AacDecoder` (symphonia con la feature `aac`). `TrackId` es un
  `String` (adam-id).
- La caché (`crates/cache`) se **recrea** si cambia el esquema (`Opened::Mismatch`). Los datos del
  usuario sobre podcasts no pueden vivir ahí.
- La salida PipeWire ya se reconfigura al cambiar la frecuencia o los canales (`configure`). Los
  podcasts suelen ir a 44,1 o 48 kHz, en mono o estéreo.

## Enfoques considerados
| Enfoque | Resumen | Decisión |
|---|---|---|
| **A. Una cola y un motor** | El motor aprende un segundo tipo de elemento, audio normal por URL. Al pulsar un episodio se carga en la cola con los no escuchados de debajo | **Elegido por el usuario.** La barra, MPRIS, el volumen y el avance y retroceso valen para todo. La continuación sale de la cola. Sirve para la radio después. Coste: tocar el núcleo del motor |
| B. Segundo reproductor aparte | Pipeline propio para podcasts y radio, compartiendo la salida | Descartado: hay que coordinar dos reproductores (barra, MPRIS, pausa cruzada) y se duplica la lógica de avance, volumen y cola |
| C. GStreamer para el audio normal | `playbin` para las URL | Descartado: unos 20–30 MB más de RAM y dependencia pesada, igual que en el diseño general |

## Diseño

### 1. Base: audio normal en el motor
- **Identificadores.** `TrackId` sigue siendo `String`. Los elementos que no son de Apple llevan un
  prefijo: `ep:<id-del-episodio>` para podcasts (y `radio:<id>` en el futuro). Nada fuera de la capa de
  fuentes interpreta el prefijo, salvo la búsqueda de metadatos de la app.
- **Fuente enrutadora.** Un `TrackSource` compuesto despacha por prefijo: los ids sin prefijo van a
  `AppleSource` y los `ep:` a una nueva fuente de audio normal. Así `Engine::spawn` recibe una sola
  fuente y la API del motor no cambia.
- **Fuente de audio normal** (crate nuevo, p. ej. `crates/http-source`, o un módulo en `player`; lo
  decide el plan). Resuelve el id a una URL mediante un resolvedor que le inyecta la app (el almacén
  de podcasts). Lee por HTTP con peticiones `Range`, sigue redirecciones (los feeds suelen pasar por
  rastreadores) y demultiplexa con symphonia (MP3 y MP4/M4A; ADTS-AAC si sale barato). Expone el audio
  como **segmentos virtuales** de unos 10 s de paquetes codificados, para encajar en el modelo
  `segment_timed` y la precarga. La duración sale del contenedor o, si falta, del `itunes:duration`
  del feed.
- **Códec en `PreparedTrack`.** `PreparedTrack.init` deja de ser exclusivo de fMP4. Hace falta un
  descriptor de códec (p. ej. `Aac { asc }` | `Mp3`) y que el worker cree el decodificador adecuado. Se
  generaliza `AacDecoder` a un decodificador de symphonia por códec y se activa la feature `mp3`. La
  ruta de Apple debe quedar funcionalmente idéntica.
- **Avance y retroceso.** Se busca el segmento virtual que contiene el instante, como hoy. La fuente
  traduce el tiempo a un desplazamiento de bytes con el seek de symphonia o, en MP3 sin índice, por
  aproximación de bitrate. Basta con una precisión de 1 s.
- **Gapless.** No aplica a podcasts. Entre episodios basta una transición normal.
- **Errores.** Los fallos HTTP se mapean a `SourceError::Network` (reintentable). Un formato no
  soportado es `Format`, y un 404/410 es `Unavailable`. El motor salta al siguiente elemento, como
  hoy.
- **Pensando en la radio:** la fuente no debe exigir una duración conocida (flujo sin fin). En esta
  versión no se implementa ese caso, pero no hay que cerrar la puerta.

### 2. Datos de podcasts
- **Almacén propio** en SQLite, en un fichero de **datos** aparte (`data_dir()/podcasts.db`), no en la
  caché. Tablas orientativas:
  - `shows(id, feed_url, title, author, description, artwork_url, subscribed, updated_at)`
  - `episodes(id, show_id, guid, title, published_at, duration_s, audio_url, mime, description)`
  - `progress(episode_id, position_s, played, updated_at)`
- **Id de episodio:** estable y derivado del `guid` del feed (o de la URL del audio si falta), con un
  hash corto. Si el feed cambia la URL del audio, el progreso se conserva.
- **Búsqueda:** `https://itunes.apple.com/search?media=podcast&term=…&country=<storefront>`. Devuelve
  `collectionId`, nombre, autor, carátula y `feedUrl`.
- **Feed:** se descarga y se parsea el RSS (`title`, `itunes:author`, `itunes:image`, `description`;
  y por cada `item`: `guid`, `title`, `pubDate`, `enclosure url/type`, `itunes:duration`). Hace falta un
  parser XML ligero (p. ej. `quick-xml`).
- **Refresco:** al abrir una ficha se muestra lo guardado y se vuelve a pedir el feed en segundo plano,
  como el SWR que ya usa `library`. Las suscripciones se refrescan al abrir la cuadrícula si llevan más
  de unas horas sin actualizar.
- **Progreso:** la app guarda la posición del episodio en curso cada ~10 s, al pausar, al cambiar de
  pista y al cerrar. Se marca como escuchado cuando la posición pasa del 95 % o quedan menos de 60 s,
  y también al terminar. Al volver a pulsar un episodio escuchado, empieza desde el principio.
- **Retomar:** al cargar un episodio con una posición guardada, la app envía `Seek` tras
  `TrackChanged`. Si el plan ve que es más limpio, puede añadirse al motor una posición inicial en
  `Load`.

### 3. Interfaz
- **Barra lateral:** nueva sección o entrada «Podcasts» (`ID_PODCASTS = "podcasts"`, icono de Adwaita
  tipo `audio-input-microphone-symbolic`). No reutiliza la entrada oculta «Radio», que es de Apple
  Music.
- **Página Podcasts:** campo de búsqueda arriba y cuadrícula de carátulas de los suscritos debajo, con el
  mismo estilo de tarjetas que Recently Added. Mientras se busca, la cuadrícula muestra los
  resultados; al vaciar el campo vuelven los suscritos.
- **Ficha del programa:** cabecera como la de los álbumes (`views/detail.rs`). Debajo, un conmutador
  Todos / No escuchados y la lista de episodios (fecha · título · duración o «quedan N min»; los
  escuchados en gris cuando se ve «Todos»).

```
┌ Podcasts ─────────────────────────────────────────┐
│ [carátula]  Nombre del programa                   │
│             Autor · [Suscrito ✓]                  │
│             Descripción…                          │
│                                                   │
│  ( Todos | •No escuchados )                       │
│  ▶ 27 nov · Título del episodio       58 min      │
│  ▶ 20 nov · Otro episodio          quedan 12 min  │
│  ▶ 13 nov · …                         1 h 04      │
└───────────────────────────────────────────────────┘
```

- **Pulsar un episodio:** `LoadAt { queue: [ese episodio], start: 0, position }`, con `position` la
  posición guardada (0 si ya estaba escuchado). La cola contiene solo ese episodio, por petición del
  usuario del 2026-11-29; no se añaden los no escuchados de debajo. Esto sustituye la cola de música,
  igual que pulsar un álbum. Añadir más a mano (futuro «Añadir a la cola») no se implementa aún.
- **Menú contextual del episodio:** Reproducir, Marcar como escuchado / no escuchado.
- **Metadatos en barra, cola y MPRIS:** para los ids `ep:` se consultan en el almacén de podcasts
  (título del episodio, nombre del programa como «artista», carátula del episodio o del programa) en
  vez de en `library`. MPRIS (`library_meta.rs`) necesita el mismo desvío.

## Lo que queda al constructor (el plan)
- Si la fuente de audio normal va en un crate nuevo o en `player`, y su nombre.
- El diseño concreto del descriptor de códec y cómo se generaliza el decodificador.
- El tamaño exacto de los segmentos virtuales y la estrategia de lectura por rangos y búfer.
- La librería de XML y la de hash para los ids.
- Cómo se cablea el almacén de podcasts en `Services` (`runtime.rs`) y en la búsqueda de metadatos.

## Decisiones tomadas por mí (para revisar)
- (Sustituido el 2026-11-29: reproducir un episodio carga solo ese episodio, sin continuación automática.)
- Filtro «No escuchados» activado por defecto.
- Umbral de escuchado: 95 % o menos de 60 s restantes.
- Volver a pulsar un episodio escuchado lo empieza desde el principio.
- Los datos de podcasts van en un fichero SQLite propio, fuera de la caché.
- Reproducir un episodio sustituye la cola de música.
