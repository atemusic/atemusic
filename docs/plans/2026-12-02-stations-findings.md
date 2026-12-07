# Hallazgos: stations (radio) en amp-api (spike)

Estado: **verificado con la cuenta real el 2026-12-02** (storefront `es`). Base: `https://amp-api.music.apple.com/v1`.
Sonda: `atemusic-spike stations-probe` (rama `spike/stations`, descartable). Mismas cabeceras y tokens que `am-api`
(sin autenticación nueva). Ids recortados; no se guardan respuestas crudas.

| # | Endpoint | HTTP | Forma de la respuesta | Viable |
|---|---|---|---|---|
| 1 | `GET /catalog/{sf}/songs/{id}?include=station` | 200 | `relationships.station.data[0]` + `included`: 1 recurso `stations` | **Sí** |
| 2 | `GET /catalog/{sf}/songs/{id}/station` | 200 | `data`: 1 `stations` (`ra.{songId}`) | **Sí** |
| 3 | `GET …/songs/{id}?views=station` | 200 | sin relación `station` (solo albums, artists) | No hace falta |
| 4 | `GET /catalog/{sf}/albums/{id}?include=station` | 200 | el álbum **no** tiene relationship `station`; el include devuelve las stations de sus canciones (`kind=songSeeded`, una por pista) | Parcial (ver conclusiones) |
| 5 | `GET /catalog/{sf}/albums/{id}/station` | 400 | `No relationship found matching 'station'` (40008) | **No** |
| 6 | `GET /catalog/{sf}/artists/{id}?include=station` | 200 | `relationships.station`: 1 `stations` `ra.{artistId}` (`kind=artistSeeded`, nombre «X y artistas similares») | **Sí** |
| 7 | `GET /catalog/{sf}/artists/{id}/station` | 200 | `data`: 1 `stations` | **Sí** |
| 8 | `POST /me/stations/next-tracks/{ra.id}` (sin body) | 200 | `{"data":[songs…]}`, **2 canciones** por llamada | **Sí** |
| 9 | ídem con body `{}` o `{"data":[]}` | 200 | igual (el body no hace falta; no se necesitó ninguna cabecera extra ni `l=`/`platform=`) | **Sí** |
| 10 | `GET /me/recent/played?limit=30` | 400 | el máximo es 20 (con `limit=20`: 200) | límite 20 |
| 11 | `GET /me/recent/played?limit=20` | 200 | stations mezcladas con albums/playlists: solo `artistOnly` (`ra.a-…`) | **Sí** |
| 12 | `GET /me/recommendations?limit=20` | 200 | 16 stations: `artistOnly`, `artistSeeded`, `user`, `discovery` | **Sí** |
| 13 | `GET /catalog/{sf}/stations?filter[featured]=apple-music-live-radio` | 200 | 7 stations `isLive=true`, `kind=streaming`, con `stationProviderName`, `supportedDrms` | Sí (otro mecanismo) |
| 14 | `GET /catalog/{sf}/stations?filter[identity]=personal` | 200 | 1 station `kind=user` («Emisora de …») | Sí |
| 15 | `POST /catalog/{sf}/stations/next-tracks/{id}` | no llegó a probarse (el 8 ya funcionó) | – | – |
| 16 | `POST /WebObjects/MZPlay.woa/wa/webPlayback` con una canción de next-tracks | 200 | assets presentes (parser `am-api` OK) | **Sí** |

## Forma de los recursos
- `stations`: `id` (`ra.{songId}`, `ra.{artistId}`, `ra.a-{artistId}`, `ra.u-…`, `ra.q-…`, `ra.{n}`), `attributes`:
  `name`, `kind`, `isLive`, `url`, `radioUrl`, `mediaKind`, `requiresSubscription`, `playParams`, `artwork`
  (+ `editorialNotes` en discovery y live; `stationProviderName`, `supportedDrms` solo en live).
- Canciones de next-tracks: `type=songs` con **id de catálogo normal** (p. ej. `1883770432`) y los atributos habituales
  (name, artistName, albumName, durationInMillis, artwork, playParams, previews, isrc, audioTraits, hasLyrics…).
  Sirven directamente para el flujo de reproducción existente.
- `kind` observados: `songSeeded`, `artistSeeded`, `artistOnly`, `user`, `discovery`, `streaming` (live).

## Conclusiones
- **¿Crear emisora desde canción?** Sí: `GET /catalog/{sf}/songs/{id}/station` da `ra.{songId}` (kind `songSeeded`).
  No hay que «crear» nada: la station ya existe por id determinista y next-tracks funciona al instante.
- **¿Desde artista?** Sí: `/artists/{id}/station` → `ra.{artistId}` (`artistSeeded`).
- **¿Desde álbum?** No hay station de álbum (`/albums/{id}/station` = 400). Alternativa: usar la station de la primera
  canción del álbum (o de la canción actual) o la del artista del álbum.
- **Lote**: **2 canciones por llamada** en todas las stations probadas (7 stations, 3 llamadas sucesivas cada una).
  Sin repetidos entre los 3 lotes (6 únicas de 6). No se probó una sesión larga; no se midió si Apple evita repetir
  tras muchas llamadas ni si hay estado del lado del servidor por usuario/station.
- **Cuándo pedir más**: al ser lotes de 2, hay que pedir el siguiente lote al empezar la penúltima/última canción
  encolada (mantener ≥2–3 canciones por delante). No se envía el historial en el body (`{"data":[]}` o vacío) y aun así
  no repite: el estado lo lleva el servidor. Riesgo: si se reabre la station, no se sabe si «recuerda» lo ya sonado.
- **Stations de Home/Recientes**: sí, su id sirve igual en next-tracks (probados `artistOnly`, `user`, `discovery`,
  `artistSeeded`: todos 200 con 2 canciones `songs`). Hoy se descartan en los parsers y podrían mostrarse.
  Las live (Apple Music 1, Hits, Country…, `isLive=true`, `kind=streaming`) son otro mecanismo (stream en directo con
  `supportedDrms`, no listas de canciones); no se probó next-tracks con ellas, solo se anota.
- **Reproducibilidad**: la primera canción devuelta por next-tracks dio assets en webPlayback.

## Riesgos
- API interna no documentada (amp-api): puede cambiar. Los lotes de 2 implican más llamadas y cola corta (latencia
  entre canciones si se pide tarde).
- Station `kind=user` («Emisora de …») y `discovery` dependen de la cuenta; los ids `ra.u-…`/`ra.q-…` son personales.
- Cada llamada next-tracks puede alterar el estado de la station en el servidor (avanza la «cola»); POST con efectos.
- No verificado: sesiones largas, cuentas sin suscripción (`requiresSubscription`), estaciones live con next-tracks,
  y qué pasa al reproducir offline.
