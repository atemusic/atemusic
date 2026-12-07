# Hallazgos: endpoints de Home y Recientes (T8, verificación de T4)

Estado: **verificado con la cuenta real el 2026-11-22** (storefront `es`). Base: `https://amp-api.music.apple.com/v1`.
Regla del diseño: la app solo usa los endpoints marcados como viables (no se inventan endpoints).

| # | Ruta | HTTP | Claves | Forma de `data` | Viable |
|---|---|---|---|---|---|
| 1 | `/me/recommendations` | 200 | data, meta | 20 × `personal-recommendation`, cada una con `relationships.contents` (5–12 elementos: albums, playlists, stations) | **Sí → Home** |
| 2 | `/me/recommendations?limit=10&l=es-ES` | 200 | data, meta, next | igual que la 1, paginado | Sí |
| 3–4 | `/me/recent/played[?limit=10]` | 200 | data, next | albums, playlists y stations mezclados | **Sí → Recently Played** |
| 5 | `/me/recent/played/tracks?limit=10` | 200 | data, next | songs | Sí (no se usa por ahora) |
| 6–7 | `/me/history/heavy-rotation` | 200 | data | 2 elementos (library-playlists, playlists) | Sí, pero pobre; no se usa |
| 8 | `/me/library/recently-added?limit=10` | 200 | data, next | library-albums y library-playlists | **Sí → Recently Added** |
| 9 | `/catalog/{sf}/genres` | 200 | data | 22 genres | Sí (no se usa por ahora) |
| 10 | `/catalog/{sf}/charts?types=albums,playlists,songs&limit=10` | 200 | meta, results | results.{albums,playlists,songs} | Sí → posible sección «Top» |
| 11 | `/editorial/{sf}/groupings` | 400 | – | – | No |
| 12 | `…groupings?platform=web&name=music&l=es-ES` | 200 | data, meta | 1 grouping, tabs con editorial-elements | Complejo; descartado |
| 13 | `…name=listen-now` | 400 | – | – | No |
| 14 | `…name=browse` | 200 | data | 1 grouping «Browse Main» | Complejo; descartado |
| 15 | `…name=radio` | 200 | data | 1 grouping «Radio - Main», 4 tabs | Descartado (radio fuera de alcance) |
| 16–18 | `…name=fitness / moods / moods-and-activities` | 400 | – | – | **No** |
| 19–21 | `/catalog/{sf}/apple-curators`, `/curators`, `/stations` | 400 | – | – | No |
| 22 | `/me/music-summaries` | 400 | – | – | No |
| 23 | `/me/library/artists?limit=10` | 200 | data, meta, next | library-artists | Sí (para «Artists» de la biblioteca, futuro) |

Nota: el título de cada `personal-recommendation` no es `attributes.name` (la sonda imprimió «-»). Lo más probable
es `attributes.title.stringForDisplay`, un objeto y no una cadena; algunas recomendaciones pueden no tener título.
La T9 debe verificarlo con un subcomando del spike antes de fijar el parser.

## Verificación de T4 (parsers de recientes)
- `recent added`: 4 páginas, **55 elementos parseados** (library-albums + library-playlists). Después de la primera
  página, Apple pagina de 10 en 10 (`offset=25,35,45…`). Los ids de biblioteca (`l.…`, `p.…`) no traen `catalog_id`
  ni `artist_id`. Es correcto: se reproducen con `library_album` y `library_playlist`.
- `recent played`: **36 elementos parseados** de 50; las stations se descartan, como estaba previsto.
  Los ids son de catálogo (`pl.…`, números).
- Conclusión: los parsers de la T4 sirven tal como están.

## Cobertura por sección de la captura de Cider

| Sección | Endpoint | Viable |
|---|---|---|
| Recently Played | `/me/recent/played` | **Sí** |
| Recomendaciones personales (Made for You, etc.) | `/me/recommendations` | **Sí** |
| Your Artists Feed | ninguno verificado | No |
| Select a Mood | `groupings name=moods` → 400 | No |
| Fitness | `groupings name=fitness` → 400 | No |

## Conclusión (para T9–T11)
Las secciones viables de la Home son «Recently Played» (fila superior) y, debajo, las recomendaciones personales,
cada una como sección horizontal con su título. Las stations se omiten. «Top» (charts) queda como opcional.
Se descartan Your Artists Feed, Select a Mood y Fitness, porque no hay ningún endpoint que funcione.

> **Nota (stations):** las stations ya no se omiten en Home ni en Recently Played; se muestran y se reproducen. Solo se descartan las radios en directo (`isLive=true`).
