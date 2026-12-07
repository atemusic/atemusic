# Profundización de la arquitectura de atemusic — diseño

Fecha: 2026-11-30. Origen: revisión `improve-codebase-architecture` (mattpocock-skills) sobre los
puntos calientes del historial reciente. Vocabulario: **módulo**, **interfaz** (todo lo que el
llamador debe saber: firma, invariantes, orden, errores), **profundidad**, **seam**, **adaptador**,
**apalancamiento** (leverage), **localidad**. Prueba del borrado: si borrar un módulo concentra la
complejidad, se gana la vida; si solo la mueve, es un pasa-tal-cual.

## Por qué

Ninguna fase añade funciones. Las ganancias son:

- **Uso de la app:** menos bloqueos de la interfaz (SQLite en el hilo de GTK); estado coherente
  entre páginas (suscrito/favorita); barra, cola y MPRIS muestran siempre lo mismo.
- **Desarrollo:** un arreglo vale en todos sitios (localidad); añadir un tipo de contenido o una
  página con botones de suscribir/favorito es un cambio local; más lógica probable sin GTK ni sin
  arrancar el engine.
- **Flujo con agentes:** módulos pequeños y delimitados → briefs más cortos para Haiku/Sonnet,
  menos «acuérdate de cambiar también X», revisión más simple.

## Objetivos, no-objetivos, anti-objetivos

- **Objetivos:** concentrar en un módulo cada concepto que hoy está repetido o disperso; abrir
  seams donde la lógica de la app hoy solo se prueba a través de GTK.
- **No-objetivos:** funciones nuevas; cambiar textos de avisos o comportamiento visible; tocar el
  formato de las bases de datos.
- **Anti-objetivos:** regresiones en reproducción gapless, radio en directo/ICY o reanudación de
  podcasts; capas nuevas que solo reenvíen llamadas (seams hipotéticos con un único adaptador sin
  razón).

## Restricciones

- Cada fase en su rama/worktree, con los tests existentes en verde antes y después
  (`cargo test --workspace`), clippy limpio.
- Comportamiento observable idéntico salvo donde una fase lo diga (fase 2: las páginas se enteran
  de cambios hechos en otras).
- Flujo del usuario: orquestador Opus planifica/revisa; cada tarea en sesión nueva con Haiku o
  Sonnet; al fusionar, borrar artefactos de compilación del worktree.

## Hallazgos y fases (orden acordado)

### Fase 1 — Trabajo fuera del hilo de GTK — **Fuerte** — *primera*

- **Hoy:** 18 copias a mano de `async_channel::bounded(1)` → `rt.spawn` →
  `tokio::task::spawn_blocking` → `glib::spawn_future_local` (+ upgrade de weak ref y toast) en
  `views/radio.rs` (4), `views/podcast_detail.rs` (5), `views/podcasts.rs` (3), `views/ctx.rs` (3),
  `views/actions.rs` (1), `app.rs` (2). 21 `spawn_blocking` en `app/src`. `library::run_write`
  (`views/library.rs`) ya cubre «futuro en tokio → resultado en GTK», pero no el caso bloqueante y
  casi nadie lo usa. Los servicios `Podcasts`/`Radio` son síncronos sobre SQLite: cada llamador debe
  acordarse de salir del hilo de GTK (fc8d9eb arregló un olvido).
- **Enfoques:**
  - **A (elegido):** ampliar el módulo existente `src/bridge.rs` (ya es el «puente hilos/tokio →
    hilo de GTK») con: ejecutar una función bloqueante y entregar el resultado en GTK; ejecutar un
    futuro en tokio y entregar el resultado en GTK (absorbe `run_write`); y una versión `async`
    de «salir a un hilo bloqueante» para usar dentro de futuros. Migrar las copias. Mecánico, bajo
    riesgo, se prueba una vez. (Inicialmente se habló de `views/bg.rs`; se cambió a `bridge.rs`
    por localidad.)
  - **B (descartado por ahora):** adaptador asíncrono de `Podcasts`/`Radio` en la app. Se solapa con
    la fase 2, que crea el módulo de suscripciones/favoritas; se reconsidera allí.
- **Decisiones:** comportamiento y textos de aviso sin cambios; `app.rs:131` (canal de arranque
  `boot_tx`/`boot_rx`) se queda como está porque es otro patrón. Un pánico en segundo plano no debe
  dejar la interfaz colgada (el `done` no se llama o recibe fallo, según el caso — lo concreta el plan).
- **Ventaja:** ~15 líneas menos por acción, desaparece esta clase de bug, mecanismo probado una vez.

### Fase 2 — Estado de suscrito/favorita — **Fuerte**

- **Hoy:** suscribir/desuscribir duplicado en `views/search.rs:453-571` y
  `views/podcast_detail.rs:235`; favorita de emisora duplicada en `views/search.rs` y
  `views/radio.rs:107`. Cada página guarda el estado a su manera (`RowFlags` en `vm/search.rs:336`,
  `BoxedAnyObject` mutado en radio, re-lectura del programa en detalle), elige su propio toast y
  nadie avisa a las demás páginas. Sin tests.
- **Dirección:** un módulo (vm/dominio) dueño de «¿está suscrito este programa / es favorita esta
  emisora?», que hace el cambio y notifica a las páginas interesadas (como ya hace `on_progress`).
  Aquí se decide si entra el enfoque B de la fase 1 (adaptador asíncrono con seam para fakes).
- **Ventaja:** páginas coherentes; reglas probables sin GTK.

### Fase 3 — Datos por tipo de pista (Apple / `ep:` / `radio:`) — **Fuerte**

- **Hoy:** la pregunta «qué es este ID y cuáles son sus datos, carátula y capacidades» se responde
  en ~8 sitios: `views/ctx.rs:82-83`, `mpris_meta.rs:25-48` (`episode_info`/`station_info`),
  `vm/podcast_meta.rs` y `vm/radio_meta.rs` (casi copias de las de MPRIS), `vm/player.rs:143,339`
  (`station_of` decide «radio» por prefijo aunque el engine ya informa `live`), `vm/progress.rs`,
  `runtime.rs:159` (`RouterSource`), `podcasts/service.rs:117`, `radio/store.rs:173`. Carátulas no
  Apple falseadas como `am_api::Artwork { width: 0, height: 0 }` (8 veces): tipo de Apple filtrado
  a podcasts y radio.
- **Dirección:** un módulo que, por tipo de contenido, resuelva datos, carátula y capacidades; barra,
  cola y MPRIS lo usan. Probable tipo de carátula neutral.
- **Ventaja:** se borran resolutores duplicados (la complejidad desaparece); un cuarto tipo
  (audiolibros, ficheros locales) sería un cambio local.

### Fase 4 — `player/src/engine/worker.rs` (1203 líneas) — **Fuerte / a explorar** — *decidir tras 1-3*

- **Hoy:** mezcla (a) comandos y cola (551-700), (b) descarga de segmentos con reintentos (92, 251),
  (c) decodificación y recorte gapless (`produce_slot`, 1087-1203: tfdt/discard, trimmer,
  `valid_left`, `bad_run`), (d) posición y cambios de formato de salida (`written`,
  `pos_sink_start`, `pos_seek_base`, `fmt`, `drain_mark`), (e) aviso de cambio de pista (`Pending`),
  (f) títulos ICY por tres caminos (`held_title`, `pending.title`, `StreamTitle`). `Slot` de 23
  campos mezcla VOD y directo. `live` significa dos cosas (`Live = Arc<AtomicUsize>` en
  `engine/mod.rs:150` y el flag de radio). 3 de 11 commits recientes son arreglos de directo/ICY.
- **Dirección:** extraer (c) a una cadena «segmentos → PCM recortado» sin tocar `sink` ni `pending`;
  extraer (d)+(e) a un módulo de «qué suena ahora».
- **Ventaja:** seek, recorte gapless y orden ICY probables sin hilo de engine (hoy los 35 tests de
  `player/tests/engine.rs` pasan por el hilo entero). Es la fase de más riesgo.

### Fase 5 — Cargador de carátulas — **A explorar** — *decidir tras 1-3*

- **Hoy:** LRU de texturas, semáforo, `ArtTask`, `decode_art`, `shrink_artwork` viven en
  `views/player_bar.rs:41-160`; `runtime.rs:140` depende de esa vista (capas al revés); 3-4
  envoltorios casi iguales en `views/library.rs:46-72`, `views/search.rs:620-633`,
  `views/profile.rs:35-53`, `views/queue.rs`.
- **Dirección:** módulo propio de carátulas que también gestione bind/unbind de filas recicladas.

### Fase 6 — `UiCtx` cajón de sastre — **A explorar** — *decidir tras 1-3*

- **Hoy:** `views/ctx.rs` mezcla reparto de eventos, metadatos, progreso y reanudación de podcasts
  (`ResumeGate`), `play_station_entry` (escribe en SQLite y luego reproduce), aviso de sin conexión y
  textos de reproducción no disponible; `send_command` vive en `player_bar.rs:34` y lo importan 4
  vistas.
- **Dirección:** sacar la reproducción a un módulo de sesión de reproducción, probable con engine
  falso; `UiCtx` queda como cableado.

### Problema transversal (fases 1, 2, 6)

`Services` (`runtime.rs:34`) expone `Arc<Podcasts>`, `Arc<Radio>`, `Arc<Library>` concretos: esa
lógica solo se prueba a través de GTK. El player sí tiene seams reales (`TrackSource`, `AudioSink`,
`MetadataSource`, con adaptadores reales y falsos).

### Prioridad baja

Las vistas importan tipos `am_api` directamente (11 ficheros); aceptable hoy, revisar si la fase 3
introduce un tipo de datos/carátula neutral.

## Qué queda al constructor

Nombres exactos, firmas y reparto en tareas de cada fase se fijan en su plan. Cada fase de 2 a 6
pasa antes por su propio diseño corto (conversación + grilling) antes de planificarse en detalle.

---

## Fase 2 — diseño (2026-11-30, aprobado el enfoque A+)

**Qué quiere el usuario:** que suscrito/favorita sean coherentes en toda la app: un cambio en una
página se refleja al momento en las demás. Sin funciones nuevas ni textos nuevos.

**Hoy:**
- Suscribir/desuscribir: `views/search.rs::toggle_subscription` (celdas `RowFlags` de
  `vm/search.rs`; toasts «Suscrito» / «Suscripción cancelada» / `net_error_text(.., Search)` /
  «Sin respuesta») y `views/podcast_detail.rs::toggle_subscription` (botón; al suscribirse vuelve
  a la rejilla con `navigation.pop`, al desuscribirse `reload()`; fallo → «No se pudo cambiar la
  suscripción»).
- Favorita: `views/search.rs::set_favorite` (toasts «Añadida a favoritas» / «Quitada de
  favoritas» / «No se pudo guardar la emisora») y `views/radio.rs::toggle_favorite` (en modo
  Favoritas recarga, si no muta la tarjeta `BoxedAnyObject`; fallo → «No se pudo guardar la
  emisora»).
- `views/podcasts.rs` (rejilla de suscritos) y la rejilla de favoritas de Radio solo se recargan
  al entrar o al cambiar de modo. Nadie avisa a nadie.

**Enfoques considerados:**
- **A.** Acciones y avisos en `UiCtx` (patrón `on_progress`). Bajo riesgo, pero la lógica quedaría
  atada a GTK.
- **B.** Módulo con un *port* sobre `Podcasts`/`Radio` y adaptadores falsos para tests.
  Descartado: SQLite es una dependencia «sustituible en local» (`Store::open_in_memory()` ya
  existe y lo usan `podcast_vm.rs`, `radio_vm.rs`, `shutdown.rs`); un port tendría un solo
  adaptador de producción → seam hipotético (codebase-design/DEEPENING.md).
- **A+ (elegido).** Módulo sin GTK `crates/app/src/vm/follows.rs` dueño de «cambiar suscripción /
  favorita» sobre los servicios concretos; `UiCtx` solo lo cablea (bridge + reparto de avisos);
  tests contra el módulo con SQLite en memoria y, para suscribirse desde un resultado de
  búsqueda (descarga el feed), `wiremock`.

**Decisiones:**
- `vm/follows.rs` hace el cambio y devuelve qué cambió (`FollowChange`); no muestra toasts ni
  sabe de páginas.
- `UiCtx` añade `on_follow(Fn(&FollowChange))` (varios suscriptores) y dos acciones que ejecutan
  el cambio fuera del hilo de GTK con `bridge`, avisan a los suscriptores **solo si fue bien** y
  después llaman al `done` del llamador con el resultado.
- **Cada página conserva su reacción propia** (sus toasts y su navegación) en el `done`: así los
  textos no cambian. Lo que cambia es que todas las páginas escuchan `on_follow`:
  - buscador: actualiza la celda `RowFlags` de ese programa/emisora;
  - detalle de podcast: si es su programa, `reload()` (botón al día);
  - rejilla de podcasts: si está en modo Suscritos, `load_subscribed()`;
  - Radio: en modo Favoritas, `load_favorites()`; si no, actualiza la tarjeta de esa emisora.
- La página que inició el cambio deja de mutar su estado a mano: lo recibe por `on_follow` como
  las demás (una sola vía).
- Arreglo pendiente de la fase 1 que entra aquí (es el mismo código): en el detalle, si la tarea
  no devuelve resultado (`None`), el botón «Suscribirse» vuelve a quedar activo.

**Comportamiento visible que cambia (intencionado):** las otras páginas se actualizan al momento.

**Queda al constructor:** nombres internos, reparto exacto de tareas.

**Seguimiento (revisión de la fase 2, no bloqueante):**
- Los oyentes de `UiCtx` (`on_progress`, `on_follow`) de cada ficha de podcast abierta nunca se
  quitan; tras cerrarla quedan cierres muertos (`Weak` sin destino). Podarlos (p. ej. oyentes que
  devuelvan si siguen vivos). Encaja en la fase 6 (`UiCtx`).
- `notify_follow` itera con `borrow()`: un oyente que llamara a `on_follow` de forma síncrona haría
  pánico. Hoy ninguno lo hace; si se toca, copiar la lista antes de iterar.

---

## Fase 3 — diseño (2026-11-30, aprobado el enfoque A)

**Qué se quiere:** que «qué tipo de pista es este id y cuáles son sus datos» se responda en un
solo sitio; barra, cola y MPRIS salen de los mismos datos; un tipo nuevo sería un cambio local. Sin
cambios visibles.

**Hoy:**
- Dos resolutores por tipo no Apple: `vm/podcast_meta.rs::episode_meta` y
  `vm/radio_meta.rs::station_meta` (→ `library::TrackMeta`, barra y cola) y
  `mpris_meta.rs::{episode_info, station_info}` (→ `mpris::TrackInfo`). Mismas reglas repetidas:
  artista = álbum = título del programa; carátula del episodio con caída a la del programa; emisora:
  título = artista = nombre, álbum «Radio», carátula = favicon.
- Reparto por prefijo de id en `views/ctx.rs:86-87` (`request_meta`), `mpris_meta.rs`
  (`CompositeMeta::meta`) y `vm/player.rs:143,339`.
- `Artwork { url, width: 0, height: 0 }` a mano en 7 sitios (`views/podcast_detail.rs`,
  `views/podcasts.rs`, `views/radio.rs`, `views/search.rs` ×2, `vm/podcast_meta.rs`,
  `vm/radio_meta.rs`).
- Corrección a la revisión inicial: `vm/player.rs:339` usa el prefijo para marcar «En directo» en
  **todas** las filas de la cola; el `live` del engine solo describe la pista actual. El prefijo es
  correcto; solo debe preguntarse en un sitio.

**Enfoques:**
- **A (elegido).** `crates/app/src/vm/media.rs`: `kind_of(id)`; un resolutor local (episodios y
  emisoras → `TrackMeta`); conversión `TrackMeta → TrackInfo` para MPRIS; helper `plain_art(url)`.
  Se borran `vm/podcast_meta.rs`, `vm/radio_meta.rs` y `episode_info`/`station_info`.
- **B (descartado).** Además, tipo de carátula neutral en toda la app: obliga a tocar `load_art` y
  todas las vistas; `am_api::Artwork` ya sirve para URLs sin plantilla (`url_for` no cambia una URL
  sin `{w}`/`{h}`). Movería complejidad, no la concentraría.
- **C (descartado).** Un trait con un adaptador por tipo: Apple es asíncrono y pasa por la caché de
  `library`; episodios/emisoras son lecturas síncronas de SQLite. Con 3 tipos fijos basta un `match`.

**Decisiones:**
- Salida idéntica a hoy en barra, cola y MPRIS (mismos títulos/artista/álbum/duración/carátula).
- `request_meta` reparte con `kind_of`: Apple → `library.track_meta_batch`; el resto → resolutor
  local en una sola salida del hilo de GTK (hoy dos).
- `CompositeMeta` usa el resolutor local + la conversión para no Apple; Apple sigue por `LibraryMeta`.
- `vm/player.rs` pregunta el tipo con `kind_of`.
- `vm/progress.rs` NO cambia: no reparte por tipo, solo extrae el id del episodio con
  `podcasts::model::episode_of` (función del dominio de podcasts).
- `runtime.rs::RouterSource` NO cambia: elige fuente de audio en el engine, otra preocupación.
- Tests sin GTK con SQLite en memoria; los tests de los resolutores borrados se trasladan al módulo
  nuevo (reemplazar, no duplicar) y se añade uno de paridad barra/MPRIS.

---

## Fase 6 — diseño (2026-11-30; el usuario pidió hacer 6 y 5 seguidas sin parar: decisiones del orquestador)

**Hoy (tras fases 1-3, `views/ctx.rs` 281 líneas):**
- Cuatro listas de oyentes con el mismo patrón a mano (`listeners` de eventos del motor,
  `meta_listeners`, `progress_listeners`, `follow_listeners`), cada una con su tipo `Box<dyn Fn>`
  y su bucle. Problemas de la revisión de la fase 2: las fichas de podcast que se cierran dejan
  oyentes muertos que nunca se quitan (`podcast_detail::open` añade dos por apertura) y los
  bucles iteran con `borrow()`, así que un oyente que se apuntara durante un aviso haría pánico.
- El aviso «Reproducción no disponible» (`playback_unavailable().unwrap_or_else(|| tr(..))`)
  está copiado en `views/player_bar.rs::send_command`, `views/podcast_detail.rs::play` y
  `UiCtx::play_station`. `send_command` vive en una vista (`player_bar.rs`) y lo importan
  `actions.rs`, `detail.rs` y `queue.rs`.

**Decisiones:**
- Módulo sin GTK `crates/app/src/listeners.rs`: `Listeners<T: ?Sized>` con `add`, `add_weak`
  (el oyente sujeta a su dueño con `Weak` y se poda solo cuando el dueño ya no existe) y `notify`
  (copia la lista antes de llamar: apuntarse durante un aviso no hace pánico; el recién apuntado
  no recibe el aviso en curso). Tests puros de Rust.
- `UiCtx` usa `Listeners` para las cuatro listas. Se mantienen `on_engine_event`, `on_meta`,
  `on_progress`, `on_follow` y se añaden variantes `_weak` para `on_progress` y `on_follow`, que son
  las que usa la ficha de podcast (única página que se crea y destruye).
- `UiCtx::engine_or_toast() -> Option<EngineHandle>` (motor o toast con el motivo) y
  `UiCtx::send(cmd)`; `send_command` desaparece de `player_bar.rs`; `play_station` y
  `podcast_detail::play` usan `engine_or_toast`. `play_episode` también lo usa: hoy, sin motor,
  «Reproducir el último episodio» del buscador no hace nada; pasa a mostrar el mismo aviso
  (cambio menor intencionado, coherente con el resto).
- **No** se extrae una «sesión de reproducción» aparte: tras las fases 1-3 los métodos de
  reproducción de `UiCtx` ya son finos y la lógica con reglas (`ProgressTracker`, `ResumeGate`)
  ya vive en `vm/progress.rs` con tests. Moverlos solo movería código (prueba del borrado).

---

## Fase 5 — diseño (2026-11-30; decisiones del orquestador, el usuario pidió hacerla sin parar)

**Hoy:**
- El cargador de carátulas (LRU de ≤ 64 texturas, semáforo de 6 descargas, `ArtTask`,
  `attach_art_task`/`cancel_art_task`, `decode_art`, `load_art`) vive en `views/player_bar.rs`
  (~40-162), y `shrink_artwork` también: `runtime.rs:140` depende de esa vista (capas al revés).
- Cinco envoltorios casi iguales para «muestra esta carátula en este widget y descarta respuestas
  viejas»: `views/library.rs::load_art`/`cancel_art` (`gtk::Picture`, clave en `widget_name`),
  `views/search.rs::load_art` (`gtk::Image`, clave en `widget_name`), `views/queue.rs::bind_row`
  (`gtk::Image`, clave en un `Rc<RefCell<Option<String>>>`), `views/player_bar.rs::Bar` (`gtk::Image`,
  campos `art_key`/`art_task`), `views/profile.rs` (`adw::Avatar`, `last_art`).

**Decisiones:**
- `crates/app/src/artwork.rs` (sin vistas): `shrink_artwork` y su test. `runtime.rs` lo importa de ahí.
- `crates/app/src/views/art.rs`: el cargador entero sale de `player_bar.rs` (mismo comportamiento) y
  añade la forma única de mostrar: trait `ArtTarget` (implementado para `gtk::Picture`, `gtk::Image`
  y `adw::Avatar`: cómo poner la textura y cómo poner el «vacío» de cada widget tal como hoy) y
  `show_art(ctx, widget, art, px)` / `cancel_art(widget)`. La clave de la petición vigente se guarda
  en el `widget_name` del widget (como ya hacen biblioteca y buscador); si se pide lo mismo que ya
  hay, no se recarga (como ya hacen cola, barra y perfil).
- **Cada llamador calcula su `px`** como hoy (`art_px(size, scale)` en casi todos; el perfil usa
  `AVATAR_PX * scale` sin redondear): se pide exactamente el mismo tamaño que ahora.
- Los cinco envoltorios desaparecen; sus llamadores usan `art::show_art`/`art::cancel_art`.
- Sin tests de GTK nuevos (los widgets necesitan pantalla); la lógica pura que se mueve
  (`shrink_artwork`) conserva su test.
