# UI al estilo Cider — plan de implementación

Diseño: `2026-11-22-cider-ui-design.md`. Restricciones globales: `2026-11-22-phase3b-ui-plan.md`
(nunca bloquear GTK, listas virtualizadas, `tr()` en todo texto). Reglas: nunca imprimir tokens, no tocar el
keyring, `git add` de rutas concretas, cargo en `~/.cargo/bin`, TDD en lógica pura (`vm/`, parsers),
pie de commit `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
Cada tarea = una sesión nueva (Haiku/Sonnet, effort medium). Verificación común: `cargo test --workspace`,
clippy sin avisos nuevos, `cargo build --release -p app`, `timeout 5 ./target/release/atemusic --no-keyring`.

## F0 — Arreglos rápidos y estructura

### T1 — Carátulas en «Mis playlists» (bug) · Haiku/Sonnet · independiente
Causa: `media-playlist-symbolic` no existe → icono `image-missing`. Cambios:
- `views/sidebar.rs`: `item_row` acepta un `gtk::Picture` de 24 px con icono de reserva
  `media-playlist-consecutive-symbolic`; `set_my_playlists` recibe `(id, nombre, Option<Artwork>)` y devuelve
  también el `Picture`.
- `views/library.rs` (~l.445): pasa `p.artwork`; carga con `load_art(ctx, &pic, art, 24)`; cancelar al
  reconstruir la lista (`cancel_art`).
- Test (vm/puro si se extrae): la fila usa reserva cuando `artwork` es `None`. Verificación manual: sin iconos rojos.

### T2 — «Ir al artista» en el menú «…» · Sonnet · independiente de T1
- `am-api`: `Song`/`Album` ganan `artist_id: Option<String>` (`#[serde(default)]`), parseado de
  `relationships/artists/data/0/id`; los endpoints de catálogo (`song`, `songs`, `album`, `search`) añaden
  `include=artists` donde aplique. Tests de parseo con JSON de ejemplo.
- `am-api`: `artist_by_name(sf, name) -> Option<Artist>` (search `types=artists&limit=1`) para fallback
  (biblioteca `i.`/`l.` o `artist_id` ausente). Test con wiremock.
- `vm/actions.rs`: `Action::GoToArtist` (nombre `go-to-artist`, `Action::ALL` pasa a 5), presente para
  `Target::Song` y `Target::Album`, no para `Playlist`; `Target::Song`/`Album` llevan lo necesario
  (`artist_id`, `artist_name`). Tests de `menu_items` por tipo.
- `views/actions.rs::run`: resuelve el id (directo o por nombre, en tokio) y navega con
  `ctx.shell.navigate_to("artist:<id>")`; toast si no se encuentra.

### T3 — Barra lateral estilo Cider · Sonnet · tras T1 (mismo archivo)
- `views/sidebar.rs`: secciones con cabecera: **Library** (Recently Added, Songs, Albums, Artists, Genres),
  **Apple Music** (Home, New, Radio), **Apple Music Playlists**, **Playlists**. Cabeceras colapsables.
- Solo se muestran entradas con página existente en esta fase (Songs, Albums, Playlists, Buscar); las demás
  se activan en sus fases (F1: Recently Added; F3: Home). Ids estables nuevos en constantes
  (`ID_HOME`, `ID_RECENT`, …) y test de la tabla de ids.
- `views/shell.rs`/`pages.rs`: registrar rutas nuevas sin cambiar las existentes.

## F1 — Recientes

### T4 — API + caché de recientes · Sonnet · independiente
- `am-api` (`library.rs`): `recently_added()` → `GET /me/library/recently-added` (mezcla álbumes y playlists)
  y `recently_played()` → `GET /me/recent/played`; modelo `RecentItem` (Album | Playlist | Station → solo los
  dos primeros, el resto se descarta). Tests wiremock con JSON de ejemplo.
- `crates/library`: `Query` SWR para ambos (TTL corto). **Primero** comprobar con `spike-cli` (T0 de F3 puede
  reutilizarse) que los endpoints responden con la cuenta real; documentar el resultado.

### T5 — Página «Recently Added» / «Recently Played» · Sonnet · tras T4, T3
- Nueva vista con rejilla de tarjetas virtualizada (reutilizar `views/library.rs` tarjetas/`CardInfo`) y
  acciones del menú compartido. Entrada «Recently Added» en la barra lateral; «Recently Played» como sección
  de la misma página (pestañas o dos bloques) — decisión del implementador, sin duplicar lógica.

## F2 — Búsqueda

### T6 — Límites y orden de secciones · Sonnet · independiente
- `vm/search.rs`: función pura `sections(results, expanded) -> Vec<Section>` con orden
  **canciones → artistas → álbumes → playlists**, 10 elementos máx. por sección y flag `has_more`; tests.
- `views/search.rs`: cada sección muestra 10 + botón «Ver todas» / «…» que expande (re-petición con
  `limit` mayor o `offset`). Pedir `limit` suficiente al servidor.

### T7 — Top Results · Sonnet · tras T6
- `am-api`: pedir `types=…,top` si el spike/prueba real confirma `results.top`; si no, calcularlo en `vm`
  (coincidencia exacta de nombre primero, luego mejor ranking). Modelo `SearchResults.top: Vec<TopItem>`.
- `views/search.rs`: bloque «Top Results» arriba (hasta 6 tarjetas 2×3 como las capturas) con carátula,
  tipo/fecha, título y «…» del menú compartido. Test del ranking.

## F3 — Home

### T8 — Spike de endpoints de Home · Sonnet · independiente (puede ir en paralelo con F1/F2)
- `spike-cli`: subcomando `home-probe` que prueba (sin imprimir tokens, respuestas redactadas a
  `spike-dump/`): `/me/recommendations`, `/me/recent/played`, `/me/history/heavy-rotation`,
  `/catalog/{sf}/genres`, `/catalog/{sf}/charts`, y los endpoints internos amp-api de la web (browse/groupings
  de Mood y Fitness; Your Artists Feed). Informe `docs/plans/2026-11-22-home-endpoints-findings.md` con
  endpoint, status, forma del JSON y qué secciones de las capturas cubre cada uno.
- Salida: lista de secciones de Home **viables** → alimenta T9–T11 (pueden ajustarse tras el informe).

### T9 — API de Home + modelos · Sonnet · tras T8
Cliente para las secciones viables; modelo `HomeSection { title, items: Vec<HomeItem> }` (tarjeta de
álbum/playlist/artista/estación); `Library` expone `home()` con SWR. Tests de parseo con fixtures reales
redactadas de T8.

### T10 — Vista Home · Sonnet · tras T9, T3
Página con secciones horizontales desplazables (flechas ‹ › como Cider): «Recently Played» (filas 3×N con
«…»), «Your Artists Feed» (tarjetas grandes), «Select a Mood» (cuadrados pequeños), «Fitness» (tarjetas).
Cada sección oculta si vacía. Entrada «Home» en la barra lateral y página por defecto.

### T11 — Pulido y verificación manual · Sonnet · al final
Checklist manual con la cuenta real (como `phase2-manual-checklist.md`): miniaturas, «Ir al artista» desde
búsqueda/biblioteca/cola, búsqueda (10 + ver todas + top), Recientes, Home. Corregir fallos menores.

## Dependencias
T1 → T3; T3 → T5, T10; T4 → T5; T6 → T7; T8 → T9 → T10; T11 al final. T1, T2, T4, T6, T8 son independientes
entre sí (T1/T3 no en paralelo: tocan `sidebar.rs`).

## Estado final (2026-11-23)
- Las tareas T1–T10 están hechas y revisadas, con las correcciones de la revisión aplicadas.
- T11 (verificación manual): el usuario ha confirmado la Home, la búsqueda (con el campo en la barra lateral) y el usuario al pie de la barra lateral.
- **Decisión del usuario:** Top Results se queda en **filas**, no en tarjetas 2×3: «me gusta más como está ahora».
- El orden de las secciones de la barra lateral sigue pendiente: Library primero, o Apple Music primero como en Cider.
