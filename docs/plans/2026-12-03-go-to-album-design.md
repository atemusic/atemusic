# «Ir al álbum» — diseño corto

Fecha: 2026-12-03. Origen: el usuario nota que el menú contextual (botón derecho y «⋯») de canciones
y álbumes no tiene «Ir al álbum». Cambio pequeño; decisiones propuestas por el orquestador y aprobadas
por el usuario («ok, adelante»).

## Objetivo / no-objetivos
- **Objetivo:** entrada «Ir al álbum» en el menú de canciones y álbumes que navega a `album:<id>`.
- **No-objetivo:** cambiar otras acciones, la vista de detalle o la navegación existente.

## Enfoques considerados
1. **(elegido)** Espejo de «Ir al artista»: `Song.album_id` leído de `relationships/albums`, acción
   `GoToAlbum`, fallback por búsqueda de nombre en el catálogo, toast si no aparece.
2. Solo con id (ocultar la entrada si falta): más simple, pero las canciones de biblioteca sin id
   quedarían sin la acción. Descartado.
3. Resolver el álbum por nombre siempre: frágil y más lento. Descartado.

## Diseño
1. `am-api`: `Song.album_id: Option<String>` (`#[serde(default)]`), parseado de
   `/relationships/albums/data/0/id` en `parse_song`; las peticiones que ya hacen `include=artists`
   para canciones pasan a `include=artists,albums` (en `catalog.rs`; el include de playlists
   `tracks,artists` + `include[songs]` se amplía igual). Nuevo `AppleMusicClient::album_by_name(sf,
   album, artist)`: busca `types=albums&limit=5` y devuelve el primero cuyo nombre (y artista, si se
   pasa) coincide exactamente sin distinguir mayúsculas; `None` si no hay.
2. `library`: método `album_by_name` en el trait `AppleMusicClient` (por defecto `Ok(None)` como el de
   artista) y en `Library` (con su storefront).
3. `app/vm/actions.rs`: `Action::GoToAlbum` («Ir al álbum», nombre GIO `go-to-album`), `AlbumLookup`
   {`Id`, `Name{album, artist}`} y `album_lookup(&Target)`; `menu_items` la coloca justo antes de
   «Ir al artista» y la omite si `album_lookup` es `None` (playlist, artista, emisora, o canción sin
   id ni nombre de álbum). Para `Target::Album` es siempre `Id(id)` (ya sea `l.…` o catálogo).
   `album_not_found_message()` = «No se encontró el álbum».
4. `app/views/actions.rs`: `go_to_album` análogo a `go_to_artist` (`navigate_to("album:<id>")`).
   Registrar la acción GIO donde se registre `go-to-artist`.
5. Dentro de la vista de ese mismo álbum (sus canciones) la entrada **no** se ofrece; en listas y
   cuadrículas de álbumes sí. Se resuelve en la vista de detalle de álbum al construir el `Target` /
   menú (el builder concreto lo decide quien implemente, siguiendo cómo `detail.rs` ya personaliza).
6. Traducción: `tr()` con el mismo mecanismo que el resto.

## Pruebas
- `am-api`: `parse_song` con `album_id`; `album_by_name` (coincidencia exacta, sin coincidencia, sin
  resultados), con fixtures nuevas/ampliadas como `artist_by_name`.
- `app/vm`: `menu_items` incluye/omite `GoToAlbum`; `album_lookup` Id/Name/None.
- Manual (pendiente del usuario): botón derecho y «⋯» sobre canción y álbum desde Búsqueda,
  Recientes, playlist y biblioteca.
