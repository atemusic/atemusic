# atemusic Fase 2 (sesión y API de Apple Music) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Un inicio de sesión real (navegador del sistema → localhost → keyring) que sustituye a la variable de entorno, y un cliente de Apple Music API completo para buscar, ver y gestionar la biblioteca y las playlists, accesible desde el CLI.

**Architecture:**
- `am-auth` gana dos piezas: `UserTokenStore`, con el keyring del escritorio por Secret Service, y `LoginFlow`, un servidor HTTP efímero en 127.0.0.1 que sirve una página con MusicKit JS y recibe el token.
- `am-api` gana modelos tipados, catálogo y biblioteca en módulos propios, y una capa de envío con reintentos (401 → refrescar el developer token, 429 → backoff).
- `spike-cli` expone los comandos nuevos.

**Tech Stack:** `oo7` (Secret Service en Rust puro), `tiny_http` (servidor de login), `open` (abrir el navegador), `serde` (modelos) y `wiremock` (tests HTTP), además de lo ya usado.

**Spec:** `docs/plans/2026-11-21-atemusic-design.md` §5.1, §5.2, §8, §10 y §6 (Fase 2). Los formatos reales de Apple descubiertos están en `docs/plans/2026-11-21-phase0-findings.md`.

**Nota del orquestador:** el usuario está ausente y ha pedido continuar. Las decisiones de este plan son del orquestador, dentro del diseño aprobado. Todo lo que requiere la cuenta real queda como **prueba manual pendiente**, en un checklist, en lugar de bloquear la tarea.

## Global Constraints

- Siguen vigentes las de las Fases 0 y 1: Rust sin C++ propio, sin código GPL, tokens siempre redactados, el token de usuario solo hacia `apple.com`/`*.apple.com`, y `cargo` en `~/.cargo/bin`.
- Prioridad del token de usuario: variable `ATEMUSIC_MEDIA_USER_TOKEN` → keyring → ninguno (en ese caso hay que hacer login).
- Atributos en el keyring: `application = "atemusic"`, `kind = "media-user-token"`. La etiqueta visible es `atemusic: Apple Music`.
- Servidor de login: solo escucha en `127.0.0.1`, puerto efímero (0), con un **nonce aleatorio** de 32 bytes en hex por intento de login. Expira a los 5 minutos y atiende un único token válido.
- Página de login: carga MusicKit JS v3 desde `https://js-cdn.music.apple.com/musickit/v3/musickit.js`. El developer token se inyecta en la página, **nunca** en la URL.
- API: base `https://api.music.apple.com/v1`; paginación siguiendo `next`; `limit` de 100 en la biblioteca y de 25 en la búsqueda.
- Reintentos de la API:
  - 401 → `tokens.invalidate()` y **1** reintento;
  - 429 → hasta **3** reintentos, respetando `Retry-After` (en segundos; por defecto 1, 2 y 4 s; máximo 10 s);
  - errores de red → **2** reintentos (0,5 s y 1 s).
- Ningún test depende de la red real. Las pruebas contra Apple son `#[ignore]` y forman parte del checklist manual.

## Review Focus

1. Login abandonado (el usuario cierra el navegador) → `LoginFlow::wait` devuelve `LoginError::Timeout` a los 5 min y el servidor se cierra; no quedan hilos ni puertos abiertos. Test en la Tarea 2 (`login_times_out`, con un timeout corto inyectable).
2. Un POST al callback con nonce incorrecto, desde otra web o proceso → 403, y el token no se acepta. Test en la Tarea 2 (`callback_rejects_bad_nonce`).
3. Keyring no disponible (sin sesión gráfica o Secret Service caído) → `UserTokenStore::load` devuelve `Err(StoreError::Unavailable)`, que se informa, y el login por pegado sigue funcionando. Test en la Tarea 1 (`resolve_falls_back_when_store_unavailable`).
4. Búsqueda con caracteres especiales (`AC/DC`, `Beyoncé`, `&`, espacios) → la consulta va bien codificada en la URL. Test en la Tarea 3 (`search_encodes_term`).
5. Biblioteca con más de 100 elementos → se siguen todas las páginas `next`, sin bucle infinito si `next` se repite. Test en la Tarea 4 (`library_follows_pagination_and_stops_on_repeat`).

## Ejecución (una sesión nueva por tarea)

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. `am-auth`: `UserTokenStore` (keyring) y resolución del token | — | Sonnet |
| 2. `am-auth`: `LoginFlow` (navegador → localhost) | 1 | Sonnet |
| 3. `am-api`: modelos, base URL inyectable y catálogo | — | Sonnet |
| 4. `am-api`: biblioteca y playlists propias | 3 | Sonnet |
| 5. `am-api`: reintentos 401/429/red | 4 | Haiku |
| 6. `spike-cli`: comandos `login`, `search`, `library`, `add` y `playlist` | 2, 5 | Sonnet |

Hay dos cadenas en paralelo: 1 → 2 (`am-auth`) y 3 → 4 → 5 (`am-api`). La 6 cierra la fase.

---

### Task 1: `am-auth` — `UserTokenStore` y resolución del token

**Files:** Create `crates/am-auth/src/store.rs`; Modify `crates/am-auth/src/session.rs`, `crates/am-auth/src/lib.rs` y `crates/am-auth/Cargo.toml`; Test `crates/am-auth/tests/store.rs`.

**Interfaces:**
- Produces:
  - `pub trait UserTokenStore: Send + Sync { fn load(&self) -> Result<Option<String>, StoreError>; fn save(&self, token: &str) -> Result<(), StoreError>; fn clear(&self) -> Result<(), StoreError>; }`. Es síncrono: la implementación con keyring usa `oo7` en modo bloqueante, o un runtime interno.
  - `pub struct KeyringStore` con `pub fn new() -> Self` (atributos según las Global Constraints).
  - `pub struct MemoryStore` (para tests y para `--no-keyring`).
  - `pub enum StoreError { Unavailable(String), Other(String) }`.
  - `pub enum TokenSource { Env, Store }`.
  - `pub fn resolve_user_session(store: &dyn UserTokenStore) -> Result<Option<(UserSession, TokenSource)>, AuthError>`, con la prioridad de las Global Constraints. Si el store devuelve `Unavailable`, se registra un aviso y se devuelve `Ok(None)` cuando no hay variable de entorno.
  - `UserSession::from_env` se conserva.
- [ ] **Step 1: Tests que fallan:**
  - `env_wins_over_store`
  - `store_used_when_no_env`
  - `none_when_empty`
  - `resolve_falls_back_when_store_unavailable`, con un store fake que devuelve `Unavailable`
  - `memory_store_roundtrip`
  - `live_keyring_roundtrip` (`#[ignore]`): guarda un valor de prueba distinto del token real, lo lee y lo borra.
  
  Los tests que tocan `ATEMUSIC_MEDIA_USER_TOKEN` se serializan con un `Mutex` estático.
- [ ] **Step 2:** `cargo test -p am-auth` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p am-auth` → PASS. `cargo test -p am-auth --test store -- --ignored live_keyring_roundtrip` se puede ejecutar: gnome-keyring está instalado. Si falla por no haber sesión gráfica, se anota y no bloquea.
- [ ] **Step 5: Commit** con `feat(am-auth): user token store on secret service and token resolution`.

### Task 2: `am-auth` — `LoginFlow`

**Files:** Create `crates/am-auth/src/login/mod.rs`, `crates/am-auth/src/login/page.html` (con `include_str!`); Test `crates/am-auth/tests/login.rs`.

**Interfaces:**
- Consumes: `DeveloperTokenProvider` y `UserTokenStore` (Tarea 1).
- Produces:
  - `pub struct LoginFlow` con:
    - `pub fn start(dev_token: &str, timeout: Duration) -> Result<LoginFlow, LoginError>`: arranca `tiny_http` en `127.0.0.1:0` en un hilo.
    - `pub fn url(&self) -> String` (`http://127.0.0.1:<puerto>/login?n=<nonce>`).
    - `pub fn wait(self) -> Result<String, LoginError>`: bloquea hasta recibir el token, o hasta `Timeout`.
  - Rutas del servidor:
    - `GET /login?n=<nonce>` → la página. Con otro nonce → 403.
    - `POST /callback`: JSON `{"nonce": "...", "token": "..."}`. Con nonce correcto y token no vacío → 200 y `wait` lo devuelve; si no → 403 o 400.
    - Cualquier otra ruta → 404.
  - Todas las respuestas llevan `Cache-Control: no-store`, y la página `Content-Security-Policy` que permite solo `js-cdn.music.apple.com` y `'self'`.
  - La página inyecta el developer token y el nonce en un `<script type="application/json" id="cfg">`, escapando `<`, `>` y `&`. Llama a `MusicKit.configure({developerToken, app:{name:"atemusic", build:"0.1"}})` y después a `music.authorize()`, envía el token al callback y muestra «Ya puedes cerrar esta pestaña». Si falla, muestra el error y las instrucciones del pegado manual.
  - `pub fn open_in_browser(url: &str) -> Result<(), LoginError>`, con el crate `open`.
  - `pub fn parse_pasted_token(input: &str) -> Option<String>`: acepta el valor de la cookie tal cual o `media-user-token=<valor>`, y recorta espacios y comillas.
  - `pub enum LoginError { Timeout, Server(String), Browser(String) }`.
- [ ] **Step 1: Tests que fallan:**
  - `serves_page_with_config_and_csp`: el GET con nonce correcto da 200, el cuerpo contiene `id="cfg"` y el developer token escapado, y lleva la cabecera CSP.
  - `login_wrong_nonce_403`.
  - `callback_rejects_bad_nonce`: 403, y `wait` sigue esperando hasta su timeout corto.
  - `callback_delivers_token`: el POST correcto hace que `wait` devuelva el token.
  - `login_times_out`: con 200 ms → `Err(Timeout)`, y después el puerto ya no acepta conexiones.
  - `parse_pasted_variants`.
- [ ] **Step 2:** `cargo test -p am-auth --test login` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p am-auth` → PASS.
- [ ] **Step 5: Commit** con `feat(am-auth): browser login flow over localhost with nonce`.

**Prueba manual pendiente del usuario**, que se anota en el checklist de la Tarea 6: hacer el login real en el navegador. Riesgo conocido: Apple podría no autorizar MusicKit JS desde el origen `http://127.0.0.1` con el token web. En ese caso queda el pegado manual, y se registra en los hallazgos.

### Task 3: `am-api` — modelos, base URL inyectable y catálogo

**Files:** Create `crates/am-api/src/models.rs`, `crates/am-api/src/catalog.rs`; Modify `crates/am-api/src/client.rs` (helpers `get_json`/`post_json` y base URLs), `crates/am-api/src/lib.rs` y `crates/am-api/Cargo.toml`; Test `crates/am-api/tests/catalog.rs` y `crates/am-api/tests/fixtures/{search.json,album.json,playlist_p1.json,playlist_p2.json,artist.json}` (sintéticos, con la forma de la Apple Music API).

**Interfaces:**
- Produces:
  - `pub struct Endpoints { pub api: String, pub play: String }`, con `Default` igual a la URL real de producción. `AppleMusicClient::with_endpoints(self, Endpoints) -> Self` solo se usa en tests con `wiremock`. Si la base no es `apple.com`, la comprobación de host se desactiva **solo** cuando el host es `127.0.0.1`.
  - En `models.rs` (serde, con campos opcionales tolerantes):
    - `Artwork { url: String, width: u32, height: u32 }` con `fn url_for(&self, px: u32) -> String`, que sustituye `{w}` y `{h}`;
    - `Song { id, name, artist_name, album_name, duration_ms: u64, track_number: Option<u32>, artwork: Option<Artwork>, playable: bool }`. `playable` es `true` si hay `playParams`;
    - `Album { id, name, artist_name, track_count, artwork, release_date: Option<String> }`;
    - `Artist { id, name, artwork }`;
    - `Playlist { id, name, curator_name: Option<String>, description: Option<String>, artwork }`;
    - `SearchResults { songs: Vec<Song>, albums: Vec<Album>, artists: Vec<Artist>, playlists: Vec<Playlist> }`.
  - En `catalog.rs` (métodos de `AppleMusicClient`):
    - `search(&self, sf: &str, term: &str, limit: u32) -> Result<SearchResults, ApiError>`, con `types=songs,albums,artists,playlists`;
    - `album(&self, sf, id) -> Result<(Album, Vec<Song>), ApiError>`, siguiendo la paginación de `relationships.tracks`;
    - `playlist(&self, sf, id) -> Result<(Playlist, Vec<Song>), ApiError>`, con la misma paginación;
    - `artist(&self, sf, id) -> Result<(Artist, Vec<Album>), ApiError>`, con `include=albums` y la paginación de sus albums.
  - `pub(crate) async fn paginate<T>(&self, first_path: &str, extract: impl Fn(&Value) -> Vec<T>) -> Result<Vec<T>, ApiError>`: sigue `next` relativo a la base y para si `next` se repite o si se superan 100 páginas.
  - Los métodos existentes (`storefront`, `collection_track_ids` y los de reproducción) siguen funcionando. `collection_track_ids` puede reimplementarse encima de `album`/`playlist`.
- [ ] **Step 1: Tests que fallan**, con fixtures parseados y `wiremock`:
  - `parses_search_results`: cuenta de cada tipo, el primer `Song.duration_ms` y `artwork.url_for(300)` sin llaves.
  - `search_encodes_term`: wiremock espera `term=AC%2FDC` o `term=AC/DC` codificado según la RFC, y el mismo trato para `Beyoncé` y `&`.
  - `playlist_follows_next`: dos páginas → 150 canciones.
  - `artist_albums`.
  - `unplayable_song_flagged`.
- [ ] **Step 2:** `cargo test -p am-api` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace` → PASS; `spike-cli` sigue compilando sin cambios de comportamiento.
- [ ] **Step 5: Commit** con `feat(am-api): typed models, injectable endpoints and catalog`.

### Task 4: `am-api` — biblioteca y playlists propias

**Files:** Create `crates/am-api/src/library.rs`; Modify `crates/am-api/src/models.rs` (tipos de biblioteca); Test `crates/am-api/tests/library.rs` y sus fixtures.

**Interfaces:**
- Consumes: `paginate`, `get_json`/`post_json`, `Endpoints` y los modelos (Tarea 3).
- Produces (métodos de `AppleMusicClient`):
  - `library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError>` (`/me/library/playlists?limit=100`). `LibraryPlaylist { id, name, can_edit: bool, artwork, catalog_id: Option<String> }`.
  - `library_albums(&self) -> Result<Vec<Album>, ApiError>` y `library_songs(&self) -> Result<Vec<Song>, ApiError>`. Los IDs de biblioteca (`l.…`, `i.…`) se conservan; `Song` gana `catalog_id: Option<String>` desde `playParams.catalogId`. Es lo que se reproduce: si no existe, se usa `id`.
  - `library_playlist_tracks(&self, id) -> Result<Vec<Song>, ApiError>`.
  - `add_to_library(&self, add: &LibraryAdd) -> Result<(), ApiError>` con `LibraryAdd { songs: Vec<String>, albums: Vec<String>, playlists: Vec<String> }` → `POST /me/library?ids[songs]=…&ids[albums]=…&ids[playlists]=…`, omitiendo los tipos vacíos. Si todo está vacío, `Ok(())` sin petición.
  - `create_playlist(&self, name: &str, description: Option<&str>, song_ids: &[String]) -> Result<LibraryPlaylist, ApiError>` → `POST /me/library/playlists` con `{"attributes":{"name","description"},"relationships":{"tracks":{"data":[{"id","type":"songs"}]}}}`.
  - `add_tracks_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<(), ApiError>` → `POST /me/library/playlists/{id}/tracks` con `{"data":[{"id","type":"songs"}]}`. Si `can_edit` es false, la API devolverá 403; se mapea a `ApiError::NotEditable`.
- [ ] **Step 1: Tests que fallan** (wiremock):
  - `library_follows_pagination_and_stops_on_repeat`
  - `add_to_library_builds_query`: comprueba el path y los query params exactos.
  - `add_to_library_empty_is_noop`: 0 peticiones.
  - `create_playlist_body`: comprueba el JSON exacto del body.
  - `add_tracks_body`
  - `not_editable_maps_403`: con una petición de añadir pistas.
- [ ] **Step 2:** `cargo test -p am-api --test library` → FAIL.
- [ ] **Step 3: Implementar.** `map_status` sigue mapeando 403 a `UserTokenInvalid` en general; la distinción `NotEditable` solo se hace en `add_tracks_to_playlist`.
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** con `feat(am-api): library listing, add to library and playlist editing`.

### Task 5: `am-api` — reintentos 401/429/red

**Files:** Modify `crates/am-api/src/client.rs` (`send`), `crates/am-auth/src/lib.rs` (trait) y `crates/am-auth/src/web_token.rs`; Test `crates/am-api/tests/retry.rs`.

**Interfaces:**
- Produces:
  - En `DeveloperTokenProvider`, `async fn invalidate(&self) {}` con implementación por defecto vacía. `WebTokenProvider` la implementa vaciando su caché.
  - `send` aplica la política de reintentos de las Global Constraints a **todas** las peticiones, incluidas las de reproducción y licencia. Excepción: el POST de licencia **no** se reintenta en 401, para no reutilizar un reto del CDM.
  - `tokio::time::sleep` para las esperas.
- [ ] **Step 1: Tests que fallan** (wiremock con respuestas en secuencia):
  - `retries_once_on_401_after_invalidate`: 401 y luego 200 → `Ok`; el fake provider registra 1 `invalidate`.
  - `second_401_is_user_token_invalid`
  - `honors_retry_after_on_429`: 429 con `Retry-After: 1` y luego 200 → `Ok`, con al menos 1 s transcurrido.
  - `gives_up_after_three_429`
  - `license_not_retried_on_401`
- [ ] **Step 2:** `cargo test -p am-api --test retry` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** con `feat(am-api): retry policy for 401, 429 and network errors`.

### Task 6: `spike-cli` — comandos de sesión, búsqueda y biblioteca

**Files:** Modify `crates/spike-cli/src/main.rs` y Create `crates/spike-cli/src/commands/{login.rs,browse.rs}`; Create `docs/plans/2026-11-21-phase2-manual-checklist.md`.

**Interfaces:**
- Consumes: todo lo anterior.
- CLI:
  - `atemusic-spike login [--paste]`: con `--paste`, lee una línea de stdin sin eco (`rpassword`) y aplica `parse_pasted_token`. Si no, arranca `LoginFlow::start` y `open_in_browser`, e imprime la URL por si no se abre sola. Guarda el token en `KeyringStore` e imprime solo `redact(...)`.
  - `atemusic-spike logout`: hace `clear`.
  - `atemusic-spike search <término…>`: imprime los 5 primeros de cada tipo con su id.
  - `atemusic-spike library playlists|albums|songs`
  - `atemusic-spike add --playlist <id>|--album <id>|--song <id>`
  - `atemusic-spike playlist create <nombre> [<song-id>…]` y `atemusic-spike playlist add <playlist-id> <song-id>…`
  - Todos los comandos, también `play` y `queue`, obtienen el token con `resolve_user_session(&KeyringStore::new())`. Si no hay ninguno: «No hay sesión: ejecuta `atemusic-spike login`», con código de salida 2.
- [ ] **Step 1: Implementar.** `cargo build --release -p spike-cli` → OK; `cargo test --workspace` → PASS.
- [ ] **Step 2: Escribir el checklist manual** `docs/plans/2026-11-21-phase2-manual-checklist.md`, con comandos exactos y el resultado esperado de cada uno:
  1. `login` por navegador
  2. `login --paste` (alternativa)
  3. `search "AC/DC"` y `search Beyoncé`
  4. `library playlists`
  5. `add --album <id>`, y comprobar en music.apple.com que aparece
  6. `playlist create "atemusic prueba" <id> <id>`
  7. `playlist add <id> <id>`
  8. `queue --playlist <id de biblioteca>`
  9. `logout`, y después `search` → mensaje «No hay sesión»
  
  Una columna «Resultado» vacía para el usuario.
- [ ] **Step 3: Commit** con `feat(spike): login, search, library and playlist commands`.

**Nota:** el usuario está ausente. Si puede ejecutar el CLI sin token, la tarea comprueba que todo lo que no necesita sesión funciona (`--help` y el error «No hay sesión» con código 2). El resto queda en el checklist.
