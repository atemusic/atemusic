# «Ir al álbum» — plan

Diseño: `docs/plans/2026-12-03-go-to-album-design.md` (léelo entero primero). Rama `feat/go-to-album`.
Reglas del repo: TDD (skill `superpowers:test-driven-development`), commits pequeños en español con el
estilo del `git log`, `cargo test` y `cargo clippy` limpios en lo que toques, no borrar ni tocar
`target/` de otras ramas. Modelo ya espejo: `artist_id` / `artist_by_name` / `go_to_artist`.

Las tareas son secuenciales (la 2 depende de la 1).

## Tarea 1 — am-api y library (datos)
1. `Song.album_id: Option<String>` (`#[serde(default)]`) en `crates/am-api/src/models.rs`; `parse_song`
   lo lee de `/relationships/albums/data/0/id`. Arreglar todos los constructores de `Song` del
   workspace (`grep -rn "artist_id: None"`), incluidos tests de otras crates.
2. `catalog.rs`: donde se pide `include=artists` de canciones (`search`, `song`, `songs`) y en
   `album`/`playlist` (`include[songs]`), pedir `artists,albums`. Los tests con mock de URL/fixtures
   deben seguir pasando (ajusta fixtures añadiendo `relationships.albums` en `song.json`/`search.json`
   y un test de `parse_song` con `album_id`).
3. `AppleMusicClient::album_by_name(sf, album, artist)` en `catalog.rs`: búsqueda `types=albums`,
   `limit=5`, primero con nombre igual (trim, minúsculas) y, si `artist` no está vacío, mismo
   `artist_name`; `None` si no hay. Tests como los de `artist_by_name` (exacto, sin coincidencia,
   sin resultados).
4. `crates/library/src/lib.rs`: método `album_by_name` en el trait (por defecto `Ok(None)`, igual que
   el de artista, línea ~63), delegación en el impl real (~145) y `Library::album_by_name(album,
   artist)` con su storefront (~400). Actualizar el mock de `library/tests/recent.rs`.
Verificación: `cargo test -p am-api -p library` y `cargo clippy` de ambos.

## Tarea 2 — app (acción y navegación)
1. `crates/app/src/vm/actions.rs`: `Action::GoToAlbum` («Ir al álbum», GIO `go-to-album`) antes de
   `GoToArtist` en `ALL`; `AlbumLookup { Id(String), Name { album, artist } }`; `album_lookup(&Target)`
   (Song: `album_id` → Id; si no, `album_name` no vacío → Name con `artist_name`; Album: `Id(id)`;
   Playlist/Artist/Station: `None`); `menu_items` la filtra con `album_lookup(t).is_some()`;
   `album_not_found_message()` = «No se encontró el álbum». Tests en el mismo módulo.
2. `crates/app/src/views/actions.rs`: manejar `Action::GoToAlbum` con `go_to_album` análogo a
   `go_to_artist` (`navigate_to("album:{id}")`, búsqueda por nombre vía `lib.album_by_name`, toast
   si no aparece). Registrar la acción GIO donde se hace con las demás (el bucle sobre `Action::ALL`).
3. Dentro de la vista de detalle de un álbum (sus propias canciones) no ofrecer «Ir al álbum»: mira
   cómo `views/detail.rs` construye los targets/menús y excluye la acción ahí (p. ej. un parámetro
   de acciones ocultas, o filtrar en la llamada), con test del vm si procede. Listas, cuadrículas de
   álbumes, Búsqueda, Recientes, playlists y biblioteca sí la muestran.
Verificación: `cargo test --workspace`, `cargo clippy --workspace`. No hace falta GTK extra: si la
compilación de `app` está bloqueada por libs GTK (ver memoria del proyecto), verifica con
`cargo test -p app --lib` si compila y dilo claramente en el informe.
