# Radios online — diseño

Fecha: 2026-11-29 · Estado: borrador para aprobación

## Intención
El usuario quiere escuchar radios online en atemusic, en la misma barra que la música y los podcasts.
Escucha sobre todo **Nectarine** (demoscene, scenemusic), **Streaming Soundtracks** y radios de música
de videojuegos. Palabras suyas: igual que en los podcasts, quiere «radios favoritas» (no son
suscripciones) «para no tener que buscar esas radios una y otra vez».

## Lo que se ha comprobado (2026-11-29)
- radio-browser.info tiene las tres. Nectarine: MP3 192 kbps (Icecast) y AAC 48 kbps; también un
  Opus que no soportamos. Streaming Soundtracks: `audio/aacp` 192 kbps, cuya cabecera ADTS es
  **AAC-LC 44,1 kHz estéreo**, que ya decodificamos. Las de videojuegos (SpriteLayer, Gamesboro, Radio
  Caprice, Classic FM Gaming) son MP3 o AAC.
- Algunas URL son listas `.pls`/`.m3u` (p. ej. la de Streaming Soundtracks) o redirigen varias veces.
- Todas envían metadatos ICY (`icy-*`, título de lo que suena si se pide `Icy-MetaData: 1`).
- Ninguna de las que usa el usuario necesita HLS.

## Objetivos
- Entrada **«Radio»** en la barra lateral, en la sección Podcasts o en una propia junto a ella (lo
  decide el plan), con un icono de Adwaita tipo `network-wireless-symbolic` o similar.
  No reutiliza la entrada oculta «Radio» de Apple Music (`ID_RADIO`); el id nuevo es distinto.
- Página como la de Podcasts: **buscador** arriba (radio-browser.info) y **cuadrícula de favoritas**
  debajo. Al escribir, la cuadrícula muestra resultados; al vaciar el campo vuelven las favoritas.
- **Favoritas:** marcar y desmarcar desde el clic derecho de una tarjeta, en resultados o en favoritas.
  Se guardan para siempre.
- **Añadir por URL:** un botón abre un diálogo con nombre y URL. La emisora va directa a favoritas. La URL
  puede ser del stream o de una lista `.pls`/`.m3u`.
- **Pulsar una emisora** la reproduce y **sustituye la cola** por esa emisora sola (igual que un
  episodio desde 2026-11-29).
- En la barra, la cola y MPRIS: nombre de la emisora como «artista», el **título ICY de lo que suena**
  como título (o el nombre de la emisora si no hay), y el logo de la emisora como carátula. En vez del
  tiempo se ve **«En directo»**, sin barra de avance ni salto.
- Si el stream se corta (red), reintenta reconectar unas veces antes de rendirse con un aviso.

## No objetivos (v1)
- HLS (`.m3u8`), Opus y Ogg Vorbis. Si una emisora usa eso, se avisa «Formato no soportado».
- Grabar, pausar en diferido o volver atrás en el directo. Pausa = parar y, al reanudar, se reconecta
  al directo.
- Historial de canciones, páginas propias de emisoras (APIs de Nectarine, etc.) y recomendaciones.
- Ficha de emisora. Una tarjeta solo se reproduce o se marca como favorita.
- Editar una emisora añadida por URL (se quita y se vuelve a añadir).

## Anti-objetivos
- Romper o degradar Apple Music o los podcasts. Las pruebas actuales siguen pasando.
- Acumular audio en memoria: un directo puede sonar horas y el uso de RAM debe quedarse plano.
- Perder favoritas porque se recree la caché.
- Molestar al directorio: radio-browser pide un User-Agent identificable y que se usen sus servidores
  espejo. Usar un nombre genérico de cliente (`atemusic/<versión>`), sin datos del usuario.

## Restricciones
- Todo en Rust; RAM de nuestro código sin el CDM ≤ 30 MiB.
- El motor es segmentado (`PreparedTrack { duration, segment_durations, … }`) y hoy exige una
  duración conocida. `PlainSource` (crate `http-source`) falla con «duración desconocida» si no la hay.
- Un solo motor y una sola cola, con `RouterSource` despachando por prefijo (como `ep:`).
- Como los podcasts, sin motor (sin sesión de Apple o sin CDM) no hay radio. Es un no-objetivo
  cambiarlo aquí.

## Enfoques considerados
| Enfoque | Resumen | Decisión |
|---|---|---|
| **A. Mismo motor, pista «en directo»** | La radio es otro tipo de elemento (`radio:<id>`) que sale por `RouterSource`; el motor aprende pistas sin duración | **Elegido** (el usuario eligió este modelo para los podcasts). Barra, MPRIS, volumen y cola valen tal cual |
| B. Reproductor aparte para la radio | Pipeline propio que comparte la salida | Descartado: coordinar dos reproductores (barra, MPRIS, pausa cruzada) |
| C. GStreamer | `playbin` para las URL | Descartado: RAM y dependencia pesada |

## Diseño

### 1. Motor: pistas en directo
- Una pista puede ser **en directo**: sin duración conocida y con segmentos que se piden sin fin
  hasta que la fuente diga que se acabó. Cómo se representa (`Option<Duration>`, un indicador
  `live`, segmentos generados bajo demanda) lo decide el plan, con la condición de que la ruta de
  Apple y de podcasts quede idéntica.
- En directo: `Seek` se ignora; no hay precarga de la siguiente pista ni gapless; los eventos de
  posición pueden seguir (tiempo escuchado) pero la UI no los muestra como avance.
- **Pausa:** al reanudar se vuelve al directo (se reabre la conexión), no se acumula lo emitido
  durante la pausa.
- **Cortes:** un error de red a mitad reintenta la conexión unas veces (p. ej. 3, con espera breve).
  Si no vuelve, la pista falla como hoy (`Network`) y el motor pasa a lo siguiente o se para.
- La memoria se mantiene acotada: solo el búfer de lectura y los pocos segmentos en vuelo.

### 2. Fuente de radio
- Ids `radio:<id>`. Un resolvedor que inyecta la app (el almacén de radios) da la URL.
- Si la URL es `.pls` o `.m3u` (por extensión o por `Content-Type`), se descarga, se toma la primera
  entrada de audio y se sigue con ella. Las redirecciones se siguen.
- Lee el stream en continuo (sin `Range`) con `Icy-MetaData: 1`, separa los bloques ICY del audio
  según `icy-metaint` y extrae `StreamTitle`. Demultiplexa MP3 o ADTS-AAC con symphonia, igual que
  `PlainSource`, y entrega segmentos virtuales de unos segundos.
- Cada cambio de `StreamTitle` llega a la app (evento nuevo del motor o un canal de la fuente; lo
  decide el plan) y actualiza barra, cola y MPRIS.
- Errores: 404/410 → `Unavailable`; formato no soportado (HLS, Opus, Ogg) → `Format` con un texto que
  la app muestra como «Formato no soportado»; red → `Network`.

### 3. Datos
- Almacén SQLite propio en el directorio de datos (`radios.db`, o una tabla nueva en `podcasts.db`;
  lo decide el plan). Nunca se borra ni se recrea.
- `stations(id, name, url, homepage, favicon_url, codec, bitrate, country, source, favorite,
  added_at)`. `source` = `radio-browser` (con su `stationuuid` como id) o `url` (id derivado de la URL
  con un hash corto).
- Búsqueda: `GET https://<espejo>/json/stations/search?name=…&hidebroken=true&order=votes&reverse=true&limit=30`.
  Se prefieren resultados con codec MP3 o AAC/AAC+. Los HLS u otros se pueden mostrar pero se marcan
  como no soportados o se filtran (lo decide el plan).
- Opcional y barato: al empezar a sonar una emisora de radio-browser, avisar con su endpoint de
  «click», como pide el directorio.

### 4. Interfaz
```
┌ Radio ────────────────────────────────────────────┐
│ [🔍 Buscar emisoras…]              [+ Añadir URL] │
│                                                   │
│ [logo]      [logo]      [logo]                    │
│ Nectarine   Streaming   SpriteLayer               │
│ MP3 192     Soundtracks Video Game Radio          │
└───────────────────────────────────────────────────┘
Barra: [logo] Título ICY · Nectarine        ⏸   En directo
```
- Tarjetas con el estilo de la cuadrícula de Podcasts: logo (o icono genérico), nombre y una línea
  secundaria (codec y bitrate, o país).
- Clic: reproducir. Clic derecho: «Reproducir», «Añadir a favoritas» / «Quitar de favoritas».
- Diálogo «Añadir URL»: nombre y URL; «Añadir» comprueba que la URL responde y que el formato es
  soportado antes de guardar, y si no muestra el motivo.
- Textos en español con `tr()`. Avisos de error concretos, no un «Sin conexión» genérico.

### 5. Buscador general (petición del usuario, 2026-11-29)
El campo «Buscar» de arriba a la izquierda (`views/search.rs`) busca también podcasts y radios.
- Debajo de las secciones de Apple Music (Top Results, Canciones, Artistas, Álbumes, Playlists) se
  añaden dos secciones: **Podcasts** (iTunes Search, como la página Podcasts) y **Radios**
  (radio-browser, como la página Radio). Tienen la misma fila y el mismo «Ver todas» que las demás.
  Top Results sigue siendo solo de Apple Music.
- Las tres búsquedas se lanzan a la vez. Cada sección aparece cuando llega su resultado, y que una
  falle no oculta las demás (la de Apple no espera a las otras).
- **Fila de podcast:** con un clic se abre la ficha del programa (`podcast_detail::open`). El menú «…»
  ofrece «Suscribirse» o «Cancelar suscripción», «Ir al podcast» y «Reproducir el último episodio».
- **Fila de radio:** con doble clic suena la emisora, igual que una canción. El menú «…» ofrece
  «Reproducir» y «Añadir a favoritas» o «Quitar de favoritas».
- **Último episodio (mi decisión):** es el más reciente del feed. Si el programa no está guardado, se
  refresca antes. Si ya se había empezado, se retoma. La cola contiene solo ese episodio.
- El estado vacío del buscador dice «Buscar» y no «Buscar en Apple Music».

## Respuestas a la revisión del constructor
- **MP3 ya está soportado:** desde los podcasts, `decode::Codec { Aac, Mp3 }`, `InitInfo::plain` y
  `AudioDecoder` decodifican MP3 y AAC-LC sin fMP4. La radio los reutiliza sin cambios.
- **Cambiar el motor está permitido:** se pueden tocar `PreparedTrack`, `TrackSource` y
  `Event::TrackChanged { duration }` (p. ej. a `Option<Duration>` o con un indicador `live`), siempre que
  Apple y podcasts se comporten igual y sus pruebas sigan pasando. `app` y `mpris` se adaptan en el
  mismo plan.
- **Memoria (mi decisión):** el presupuesto de 30 MiB incluye los búferes de symphonia, de ICY y los
  segmentos en vuelo. Un límite duro de 2–3 segmentos con contrapresión sobre la lectura HTTP. Que el
  servidor cierre durante una pausa larga es aceptable, porque al reanudar se reconecta.
- **Pruebas (mi decisión):** sin red real. Servidor HTTP falso local, como en
  `crates/http-source/tests/support/mod.rs`, para el stream, las listas `.pls`/`.m3u`, ICY y radio-browser.
- **MPRIS (mi decisión):** en directo se omite `mpris:length`, que es opcional en la especificación, y
  `CanSeek` = false. En la cola, en lugar de la duración se lee «En directo».

## Lo que queda al constructor (el plan)
- La representación de la pista en directo en el motor y cómo se ignora el seek.
- Si la fuente de radio va en `http-source` o en un crate nuevo, y cómo comparte código con
  `PlainSource`.
- Cómo llega el título ICY a la app.
- Dónde viven las favoritas (fichero o tabla) y el crate del almacén (`podcasts` o uno nuevo `radio`).
- La elección del espejo de radio-browser (`all.api.radio-browser.info` o uno fijo con respaldo).
- Dónde va la entrada en la barra lateral.

## Decisiones tomadas por mí (para revisar)
- Sin ficha de emisora: clic reproduce, clic derecho marca como favorita.
- La emisora añadida por URL va directa a favoritas.
- Pausa en directo = al reanudar se vuelve al directo.
- Reintento automático de unos pocos intentos si se corta.
- Fuera HLS, Opus y Ogg en v1; se avisa como «Formato no soportado».
- Título ICY como título de la pista y nombre de la emisora como artista.
