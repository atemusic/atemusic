# atemusic Fase 3a (caché y capa de biblioteca) — Plan de implementación

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Una caché local en SQLite con las carátulas en disco y una capa `library` de casos de uso con *stale-while-revalidate*, lista para que la interfaz GTK (Fase 3b) pinte al instante desde la caché y refresque en segundo plano.

**Architecture:**
- `crates/cache` (rusqlite): entidades serializadas en JSON, listas ordenadas de IDs con marca de tiempo, y carátulas como ficheros en `~/.cache/atemusic/artwork/` con un límite de tamaño LRU.
- `crates/library`: envuelve `am-api` + `cache`. Cada consulta devuelve primero lo cacheado y emite después la versión fresca por un canal. También guarda los metadatos de pistas que necesitan MPRIS y la interfaz.

**Tech Stack:** rusqlite (feature `bundled`), serde/serde_json, sha2 (nombres de fichero de carátulas), tokio, y los modelos de `am-api` (Fase 2, Tareas 3 y 4).

**Spec:** `docs/plans/2026-11-21-atemusic-design.md` §5.5 y §10 («`cache` es un crate propio que usa `library`; sin modo offline; stale-while-revalidate; TTL configurable»).

**Nota del orquestador:** se separa la Fase 3 en 3a (sin GTK; se puede hacer ya) y 3b (interfaz; necesita `libgtk-4-dev` y `libadwaita-1-dev`, que debe instalar el usuario). Las decisiones son del orquestador, dentro del diseño aprobado.

## Global Constraints

- Las de las Fases 0–2 siguen vigentes; `cargo` está en `~/.cargo/bin`.
- Base de datos en `$XDG_CACHE_HOME/atemusic/cache.sqlite3` (por defecto `~/.cache/atemusic/`). Carátulas en `…/atemusic/artwork/<sha256(url_plantilla)>_<px>.jpg`.
- Límite de carátulas: **200 MB**. Al superarlo se borran las menos usadas recientemente (por `atime` registrado en la tabla) hasta bajar al 80 %.
- TTL por defecto: biblioteca **10 min**, búsquedas **1 h**, detalles de catálogo **24 h**. Pasado el TTL se devuelve el dato (*stale*) y se refresca.
- Esquema versionado con `PRAGMA user_version = 1`. Si la versión no coincide, la caché se borra y se recrea: es una caché, no un dato del usuario.
- Nunca se cachean audio ni tokens.
- La base de datos se abre con `journal_mode=WAL` y una sola conexión por proceso, detrás de un `Mutex`.

## Review Focus

1. Base de datos corrupta o de un esquema antiguo → se recrea sin pánico, y la app arranca vacía. Test en la Tarea 1 (`corrupt_db_is_recreated`).
2. Carátula que falla al descargar → no se cachea un fichero vacío ni a medias (escritura atómica: temporal + rename). Test en la Tarea 1 (`artwork_write_is_atomic`).
3. Refresco que falla (sin red o 401) → el dato cacheado sigue disponible y el error llega por el canal, sin borrar la caché. Test en la Tarea 2 (`refresh_error_keeps_stale`).
4. Dos refrescos simultáneos de la misma clave → solo una petición a la API. Test en la Tarea 2 (`concurrent_refresh_dedup`).
5. Límite de carátulas superado → se poda hasta el 80 % sin borrar el fichero que se está devolviendo. Test en la Tarea 1 (`artwork_prune_lru`).

## Ejecución

| Tarea | Depende de | Modelo |
|---|---|---|
| 1. crate `cache` | — | Sonnet |
| 2. crate `library` (SWR, metadatos de pista) | 1, Fase 2 Tareas 3 y 4 | Sonnet |

---

### Task 1: crate `cache`

**Files:** Create `crates/cache/{Cargo.toml,src/lib.rs,src/schema.rs,src/artwork.rs}`; Test `crates/cache/tests/{store.rs,artwork.rs}`.

**Interfaces:**
- Produces:
  - `pub struct Cache` con:
    - `pub fn open(dir: &Path) -> Result<Cache, CacheError>`
    - `pub fn open_default() -> Result<Cache, CacheError>` (XDG)
    - `pub fn put_entity<T: Serialize>(&self, kind: &str, id: &str, v: &T) -> Result<(), CacheError>`
    - `pub fn get_entity<T: DeserializeOwned>(&self, kind: &str, id: &str) -> Result<Option<Cached<T>>, CacheError>`
    - `pub fn put_list(&self, key: &str, ids: &[String]) -> Result<(), CacheError>`
    - `pub fn get_list(&self, key: &str) -> Result<Option<Cached<Vec<String>>>, CacheError>`
    - `pub fn clear(&self) -> Result<(), CacheError>`
  - `pub struct Cached<T> { pub value: T, pub updated_at: i64 }` con `fn is_fresh(&self, ttl: Duration, now: i64) -> bool`.
  - Tablas:
    - `entities(kind TEXT, id TEXT, json TEXT, updated_at INTEGER, PRIMARY KEY(kind,id))`
    - `lists(key TEXT PRIMARY KEY, ids TEXT, updated_at INTEGER)`
    - `artwork(file TEXT PRIMARY KEY, bytes INTEGER, last_used INTEGER)`
  - `pub struct ArtworkStore` (dentro de `Cache`: `cache.artwork()`) con:
    - `pub fn path_for(&self, url_template: &str, px: u32) -> PathBuf`
    - `pub fn get(&self, url_template: &str, px: u32) -> Option<PathBuf>`, que actualiza `last_used`
    - `pub fn put(&self, url_template: &str, px: u32, bytes: &[u8]) -> Result<PathBuf, CacheError>`: escritura atómica y después poda si se supera el límite. El límite se puede inyectar para los tests.
  - `pub enum CacheError` (thiserror).
- [ ] **Step 1: Tests que fallan:**
  - `entity_roundtrip`
  - `list_roundtrip_preserves_order`
  - `freshness_by_ttl`
  - `corrupt_db_is_recreated`: escribir basura en `cache.sqlite3` → `open` da `Ok` y la caché está vacía.
  - `old_schema_is_recreated`: `user_version = 0` → la caché queda vacía.
  - `artwork_write_is_atomic`: simular un fallo antes del rename → no existe `path_for`.
  - `artwork_prune_lru`: límite de 1 KB y 5 ficheros de 300 B → quedan los más recientes y el total es ≤ 80 %.
- [ ] **Step 2:** `cargo test -p cache` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test -p cache` → PASS; `cargo build --workspace` OK.
- [ ] **Step 5: Commit** con `feat(cache): sqlite metadata cache and artwork store`.

### Task 2: crate `library`

**Files:** Create `crates/library/{Cargo.toml,src/lib.rs,src/swr.rs,src/tracks.rs}`; Test `crates/library/tests/{swr.rs,tracks.rs}`.

**Interfaces:**
- Consumes: `Cache` (Tarea 1); `AppleMusicClient` y sus métodos de catálogo y biblioteca, y los modelos `Song`, `Album`, `Playlist`, `LibraryPlaylist`, `SearchResults` y `Artwork` (Fase 2, Tareas 3 y 4).
- Produces:
  - `#[async_trait] pub trait MusicApi: Send + Sync`: un subconjunto de `AppleMusicClient` que usa `library`, para poder usar fakes en los tests. Se implementa para `AppleMusicClient`.
  - `pub struct Library` con `pub fn new(api: Arc<dyn MusicApi>, cache: Arc<Cache>, storefront: String, rt: tokio::runtime::Handle) -> Self`.
  - `pub enum Update<T> { Fresh(T), Failed(String) }` y `pub struct Query<T> { pub cached: Option<T>, pub updates: tokio::sync::mpsc::Receiver<Update<T>> }`.
    - Si lo cacheado está fresco según el TTL, no se refresca y el canal se cierra sin mensajes.
    - Si no, se refresca una vez.
  - Consultas:
    - `library_playlists() -> Query<Vec<LibraryPlaylist>>`
    - `library_albums() -> Query<Vec<Album>>`
    - `library_songs() -> Query<Vec<Song>>`
    - `playlist(id) -> Query<(Playlist, Vec<Song>)>`
    - `album(id) -> Query<(Album, Vec<Song>)>`
    - `artist(id) -> Query<(Artist, Vec<Album>)>`
    - `search(term) -> Query<SearchResults>`
  - Operaciones de escritura, que invalidan las listas afectadas:
    - `add_to_library(LibraryAdd)`
    - `create_playlist(name, desc, ids)`
    - `add_tracks_to_playlist(id, ids)`
  - Metadatos de pista para MPRIS y la interfaz:
    - `pub struct TrackMeta { pub id: String, pub title: String, pub artist: String, pub album: String, pub duration: Duration, pub artwork: Option<Artwork> }`
    - `pub async fn track_meta(&self, id: &str) -> Option<TrackMeta>`: primero busca en la caché (toda `Song` vista por cualquier consulta se guarda como entidad `song`); si no está, pide la canción al catálogo.
    - `pub fn track_meta_cached(&self, id: &str) -> Option<TrackMeta>`, síncrona, para MPRIS.
  - `pub async fn artwork_file(&self, art: &Artwork, px: u32) -> Option<PathBuf>`: caché en disco o descarga con el `reqwest::Client` (no hace falta token para las carátulas).
  - Deduplicación: un mapa de refrescos en vuelo por clave.
- [ ] **Step 1: Tests que fallan** con un `FakeApi` que cuenta llamadas y se puede configurar para fallar:
  - `first_query_has_no_cache_then_fresh`
  - `fresh_cache_skips_refresh`
  - `stale_cache_refreshes_once`
  - `refresh_error_keeps_stale`
  - `concurrent_refresh_dedup`: dos `library_playlists()` simultáneas → 1 llamada.
  - `write_invalidates_list`: `add_to_library` → la siguiente `library_albums()` refresca.
  - `track_meta_from_seen_songs`: tras `album(id)`, `track_meta_cached(song_id)` es `Some` sin llamadas extra.
- [ ] **Step 2:** `cargo test -p library` → FAIL.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** con `feat(library): stale-while-revalidate library service and track metadata`.
