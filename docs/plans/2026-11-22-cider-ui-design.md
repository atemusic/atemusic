# UI al estilo Cider — diseño

Referencias: capturas de Cider/Apple Music web del usuario (Home con Recently Played, Your Artists Feed,
Select a Mood, Fitness; búsqueda con Top Results + Artists/Albums/Songs; barra lateral con secciones).

## Intención
El usuario prueba atemusic con su cuenta real y quiere acercar la UI a Apple Music web / Cider: más
descubrimiento (Home, Recientes), búsqueda más útil y navegación lateral familiar.

## Objetivos
1. **Miniaturas** de «Mis playlists» (barra lateral) con la carátula real.
2. **Recientes** en la biblioteca (Recently Added y Recently Played).
3. **«Ir al artista»** en el menú «…» de canciones y álbumes.
4. **Búsqueda**: Top Results + 10 canciones máx. con «Ver todas»; orden canciones → artistas → álbumes → playlists, mismo criterio (10 + «Ver todas») en cada sección.
5. **Home** (≠ Recientes): Recently Played, Your Artists Feed, Select a Mood, Fitness…
6. **Barra lateral** tipo Cider: Apple Music (Home, New, Radio…), Library (Recently Added, Songs, Albums, Artists, Genres…), Apple Music Playlists, Playlists.

## No-objetivos
Podcasts, Concerts, Radio funcional (la entrada puede existir deshabilitada u oculta), reproducción de
nada nuevo (el motor no cambia), temas oscuros/rojos de Cider (se mantiene libadwaita).

## Anti-objetivos
Bloquear el hilo de GTK; listas no virtualizadas; endpoints inventados sin verificar; imprimir tokens;
tocar el keyring. Cada sección sin datos debe degradar a «vacía/oculta», no a error.

## Restricciones
Las de `2026-11-22-phase3b-ui-plan.md`: nunca bloquear GTK, listas virtualizadas, `tr()` en todo texto.
Menú compartido en `crates/app/src/{vm,views}/actions.rs`; cargador de carátulas `views/library.rs::load_art`.

## Hallazgos del código
- **Miniaturas (causa raíz)**: `sidebar.rs::set_my_playlists` usa el icono `media-playlist-symbolic`, que
  **no existe** en Adwaita (existe `media-playlist-consecutive-symbolic`) → GTK pinta `image-missing` (el
  «prohibido» rojo). La barra lateral nunca carga artwork; recibe solo `(id, nombre)`.
  `LibraryPlaylist.artwork` ya existe en el modelo. Decidido por el usuario: cargar carátula real (24 px)
  con el cargador existente y `media-playlist-consecutive-symbolic` como reserva.
- **«Ir al artista»**: `Song` y `Album` solo traen `artist_name`, sin id de artista. `DetailRef::Artist` y la
  navegación `artist:<id>` ya existen. Hay que obtener el id: (a) parsear `relationships.artists` pidiendo
  `include=artists` en catálogo; (b) para elementos de biblioteca (`i.`/`l.`) o si falta, **fallback**: buscar
  el artista por nombre en el catálogo (`types=artists&limit=1`). Decisión del diseñador: implementar el fallback
  siempre y (a) como optimización.
- **Búsqueda**: `search()` pide `limit` único para los 4 tipos y `SearchResults` no trae «top results». La API
  pública devuelve `results.top` solo con `types=…,top` (a verificar en el spike).
- **Endpoints Apple** (a confirmar con spike, no asumidos): públicos `GET /me/recent/played`,
  `/me/library/recently-added`, `/me/recommendations`, `/me/history/heavy-rotation`, `/catalog/{sf}/genres`,
  `/catalog/{sf}/charts`; internos amp-api (web) para Home editorial (Mood, Fitness, «browse»/«groupings»). Mood y
  Fitness **no** están en la API pública documentada.

## Enfoques considerados (Home)
- **A. Spike primero, Home con lo que responda (elegido por el usuario)**: tarea de spike en `spike-cli`
  que vuelca (redactado) las respuestas; el plan de Home se concreta después.
- B. Solo endpoints públicos: seguro, pero sin Mood/Fitness.
- C. Maqueta con datos fijos: rápido, pero no entrega valor real.

## Fases (orden valor/dificultad, elegido por el usuario)
- **F0** miniaturas + «Ir al artista» + barra lateral Cider (estructura, sin páginas nuevas).
- **F1** Recientes.
- **F2** búsqueda.
- **F3** Home (spike → implementación).

## Decisiones del diseñador (marcadas como mías)
- La barra lateral se rehace con secciones colapsables (`Apple Music`, `Library`, `Apple Music Playlists`,
  `Playlists`); entradas sin página aún (Home, New, Radio, Genres, Artists) se **añaden cuando su página existe**,
  nunca como enlaces muertos.
- «Recently Added» y «Recently Played» comparten componente de tarjetas/filas con las listas existentes.
- Reutilizar `Library` (caché SWR de `crates/library`) para todo dato nuevo; sin llamadas directas desde GTK.

## Qué queda al implementador
Detalle de widgets, textos exactos (`tr()`), límites de caché, tamaños de tarjeta, y los parsers según las
respuestas reales del spike.
