//! Capa de casos de uso: `am-api` + `cache` con stale-while-revalidate.
mod home;
mod profile;
mod recent;
mod swr;
mod tracks;

use std::sync::Arc;
use std::time::Duration;

use am_api::{
    Album, ApiError, AppleMusicClient, Artist, LibraryAdd, LibraryPlaylist, Playlist, SearchResults, Song, Station,
};
use async_trait::async_trait;
use cache::Cache;

pub use am_api::Artwork;
pub use am_api::HomeSection;
pub use am_api::RecentItem;
pub use am_api::UserProfile;
pub use swr::{Query, Update};
pub use tracks::TrackMeta;

use swr::{Ctx, Swr};

pub(crate) const SONG: &str = "song";
const ALBUM: &str = "album";
/// Álbumes de la biblioteca (`l.…`): espacio de ids distinto al del catálogo.
const LIB_ALBUM: &str = "library_album";
const PLAYLIST: &str = "playlist";
const ARTIST: &str = "artist";
const LIB_PLAYLIST: &str = "library_playlist";
const SEARCH: &str = "search";
const SEARCH_LIMIT: u32 = 25;

/// Subconjunto de `AppleMusicClient` que usa `library` (permite fakes en los tests).
#[async_trait]
pub trait MusicApi: Send + Sync {
    async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError>;
    async fn library_albums(&self) -> Result<Vec<Album>, ApiError>;
    async fn library_songs(&self) -> Result<Vec<Song>, ApiError>;
    async fn search(&self, sf: &str, term: &str, limit: u32) -> Result<SearchResults, ApiError>;
    async fn album(&self, sf: &str, id: &str) -> Result<(Album, Vec<Song>), ApiError>;
    /// Álbum de la biblioteca (`l.…`) con sus pistas.
    async fn library_album(&self, id: &str) -> Result<(Album, Vec<Song>), ApiError>;
    /// Canciones del catálogo por ids (la implementación real las trocea en lotes de 300).
    async fn songs(&self, sf: &str, ids: &[String]) -> Result<Vec<Song>, ApiError>;
    async fn playlist(&self, sf: &str, id: &str) -> Result<(Playlist, Vec<Song>), ApiError>;
    async fn artist(&self, sf: &str, id: &str) -> Result<(Artist, Vec<Album>), ApiError>;
    /// Canción suelta del catálogo; `None` si no existe.
    async fn song(&self, sf: &str, id: &str) -> Result<Option<Song>, ApiError>;
    /// Canciones de una playlist propia (`p.…`).
    async fn library_playlist_tracks(&self, id: &str) -> Result<Vec<Song>, ApiError>;
    async fn add_to_library(&self, add: &LibraryAdd) -> Result<(), ApiError>;
    async fn create_playlist(
        &self,
        name: &str,
        description: Option<&str>,
        song_ids: &[String],
    ) -> Result<LibraryPlaylist, ApiError>;
    async fn add_tracks_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<(), ApiError>;
    /// Artista del catálogo con ese nombre exacto; `None` si no hay. Por defecto, `None`.
    async fn artist_by_name(&self, _sf: &str, _name: &str) -> Result<Option<Artist>, ApiError> {
        Ok(None)
    }
    /// Álbum del catálogo con ese nombre (y artista, si no está vacío) exactos; `None` si no hay.
    /// Por defecto, `None`.
    async fn album_by_name(&self, _sf: &str, _album: &str, _artist: &str) -> Result<Option<Album>, ApiError> {
        Ok(None)
    }
    /// Station de una canción del catálogo. Por defecto, `None`.
    async fn station_of_song(&self, _sf: &str, _id: &str) -> Result<Option<Station>, ApiError> {
        Ok(None)
    }
    /// Station de un artista del catálogo. Por defecto, `None`.
    async fn station_of_artist(&self, _sf: &str, _id: &str) -> Result<Option<Station>, ApiError> {
        Ok(None)
    }
    /// Siguiente lote de canciones de una station. Por defecto, vacío.
    async fn next_tracks(&self, _station_id: &str) -> Result<Vec<Song>, ApiError> {
        Ok(Vec::new())
    }
    /// Recién añadido a la biblioteca (provisional). Por defecto, vacío (fakes antiguos).
    async fn recently_added(&self) -> Result<Vec<RecentItem>, ApiError> {
        Ok(Vec::new())
    }
    /// Reproducido recientemente (provisional). Por defecto, vacío.
    async fn recently_played(&self) -> Result<Vec<RecentItem>, ApiError> {
        Ok(Vec::new())
    }
    /// Perfil del usuario. Por defecto, `None`.
    async fn profile(&self) -> Result<Option<UserProfile>, ApiError> {
        Ok(None)
    }
    /// Secciones de recomendaciones de la Home. Por defecto, vacío.
    async fn home(&self) -> Result<Vec<HomeSection>, ApiError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl MusicApi for AppleMusicClient {
    async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError> {
        AppleMusicClient::library_playlists(self).await
    }
    async fn library_albums(&self) -> Result<Vec<Album>, ApiError> {
        AppleMusicClient::library_albums(self).await
    }
    async fn library_songs(&self) -> Result<Vec<Song>, ApiError> {
        AppleMusicClient::library_songs(self).await
    }
    async fn search(&self, sf: &str, term: &str, limit: u32) -> Result<SearchResults, ApiError> {
        AppleMusicClient::search(self, sf, term, limit).await
    }
    async fn album(&self, sf: &str, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        AppleMusicClient::album(self, sf, id).await
    }
    async fn library_album(&self, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        AppleMusicClient::library_album(self, id).await
    }
    async fn songs(&self, sf: &str, ids: &[String]) -> Result<Vec<Song>, ApiError> {
        AppleMusicClient::songs(self, sf, ids).await
    }
    async fn playlist(&self, sf: &str, id: &str) -> Result<(Playlist, Vec<Song>), ApiError> {
        AppleMusicClient::playlist(self, sf, id).await
    }
    async fn artist(&self, sf: &str, id: &str) -> Result<(Artist, Vec<Album>), ApiError> {
        AppleMusicClient::artist(self, sf, id).await
    }
    async fn song(&self, sf: &str, id: &str) -> Result<Option<Song>, ApiError> {
        AppleMusicClient::song(self, sf, id).await
    }
    async fn library_playlist_tracks(&self, id: &str) -> Result<Vec<Song>, ApiError> {
        AppleMusicClient::library_playlist_tracks(self, id).await
    }
    async fn add_to_library(&self, add: &LibraryAdd) -> Result<(), ApiError> {
        AppleMusicClient::add_to_library(self, add).await
    }
    async fn create_playlist(
        &self,
        name: &str,
        description: Option<&str>,
        song_ids: &[String],
    ) -> Result<LibraryPlaylist, ApiError> {
        AppleMusicClient::create_playlist(self, name, description, song_ids).await
    }
    async fn add_tracks_to_playlist(&self, playlist_id: &str, song_ids: &[String]) -> Result<(), ApiError> {
        AppleMusicClient::add_tracks_to_playlist(self, playlist_id, song_ids).await
    }
    async fn artist_by_name(&self, sf: &str, name: &str) -> Result<Option<Artist>, ApiError> {
        AppleMusicClient::artist_by_name(self, sf, name).await
    }
    async fn album_by_name(&self, sf: &str, album: &str, artist: &str) -> Result<Option<Album>, ApiError> {
        AppleMusicClient::album_by_name(self, sf, album, artist).await
    }
    async fn station_of_song(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        AppleMusicClient::station_of_song(self, sf, id).await
    }
    async fn station_of_artist(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        AppleMusicClient::station_of_artist(self, sf, id).await
    }
    async fn next_tracks(&self, station_id: &str) -> Result<Vec<Song>, ApiError> {
        AppleMusicClient::next_tracks(self, station_id).await
    }
    async fn recently_added(&self) -> Result<Vec<RecentItem>, ApiError> {
        AppleMusicClient::recently_added(self).await
    }
    async fn recently_played(&self) -> Result<Vec<RecentItem>, ApiError> {
        AppleMusicClient::recently_played(self).await
    }
    async fn profile(&self) -> Result<Option<UserProfile>, ApiError> {
        AppleMusicClient::social_profile(self).await
    }
    async fn home(&self) -> Result<Vec<HomeSection>, ApiError> {
        AppleMusicClient::recommendations(self).await
    }
}

/// Tiempos de vida de la caché antes de refrescar.
#[derive(Debug, Clone, Copy)]
pub struct Ttl {
    pub library: Duration,
    pub search: Duration,
    pub detail: Duration,
}

impl Default for Ttl {
    fn default() -> Self {
        Ttl {
            library: Duration::from_secs(10 * 60),
            search: Duration::from_secs(60 * 60),
            detail: Duration::from_secs(24 * 60 * 60),
        }
    }
}

#[derive(Clone)]
pub struct Library {
    pub(crate) ctx: Arc<Ctx>,
    pub(crate) storefront: String,
    pub(crate) http: reqwest::Client,
    rt: tokio::runtime::Handle,
    ttl: Ttl,
    /// Espera antes de reintentar una canción cuya petición de metadatos falló.
    meta_retry: Duration,
    /// Reduce las carátulas sin plantilla `{w}x{h}` (podcasts) antes de guardarlas en disco.
    art_shrinker: Option<ArtShrinker>,
}

/// `(bytes descargados, px pedidos)` → imagen reducida a como mucho `px`; `None` si no se pudo.
pub type ArtShrinker = Arc<dyn Fn(Vec<u8>, u32) -> Option<Vec<u8>> + Send + Sync>;

impl Library {
    pub fn storefront(&self) -> &str {
        &self.storefront
    }

    pub fn new(api: Arc<dyn MusicApi>, cache: Arc<Cache>, storefront: String, rt: tokio::runtime::Handle) -> Self {
        Library {
            ctx: Arc::new(Ctx { api, cache, swr: Swr::default(), meta: Default::default() }),
            storefront,
            http: reqwest::Client::new(),
            rt,
            ttl: Ttl::default(),
            meta_retry: tracks::META_RETRY,
            art_shrinker: None,
        }
    }

    pub fn with_ttl(mut self, ttl: Ttl) -> Self {
        self.ttl = ttl;
        self
    }

    /// Cambia la espera (por defecto 60 s) antes de reintentar metadatos que fallaron.
    pub fn with_meta_retry(mut self, wait: Duration) -> Self {
        self.meta_retry = wait;
        self
    }

    pub fn with_art_shrinker(mut self, f: ArtShrinker) -> Self {
        self.art_shrinker = Some(f);
        self
    }

    pub fn with_http(mut self, http: reqwest::Client) -> Self {
        self.http = http;
        self
    }

    // ---- consultas ----
    //
    // Hilos: todos los métodos `async` de este tipo se pueden esperar desde el hilo de la
    // interfaz (p. ej. con `glib::spawn_future_local`): la lectura de caché se hace en
    // `spawn_blocking` y la escritura del refresco, en una sola transacción también fuera del
    // hilo que llama. Las consultas devuelven un `Query` con lo cacheado y un canal de
    // actualizaciones (`tokio::sync::mpsc::Receiver`), que se puede esperar desde cualquier
    // ejecutor. El único método síncrono que toca disco es `track_meta_cached` (una fila; ver su documentación).

    pub async fn library_playlists(&self) -> Query<Vec<LibraryPlaylist>> {
        self.list_query("library_playlists", LIB_PLAYLIST, self.ttl.library, |a| Box::pin(async move { a.library_playlists().await }), |p| {
            p.id.clone()
        })
        .await
    }

    pub async fn library_albums(&self) -> Query<Vec<Album>> {
        self.list_query("library_albums", LIB_ALBUM, self.ttl.library, |a| Box::pin(async move { a.library_albums().await }), |a| {
            a.id.clone()
        })
        .await
    }

    pub async fn library_songs(&self) -> Query<Vec<Song>> {
        let cached = self.blocking(|c| read_list::<Song>(c, "library_songs", SONG)).await.flatten();
        swr::run(
            &self.ctx,
            &self.rt,
            "library_songs".into(),
            self.ttl.library,
            cached,
            Box::new(|a| Box::pin(async move { a.library_songs().await })),
            Box::new(move |c, v: &Vec<Song>| {
                let _ = c.transaction(|tx| {
                    put_songs(tx, v)?;
                    tx.put_list("library_songs", &v.iter().map(|s| s.id.clone()).collect::<Vec<_>>())
                });
            }),
        )
    }

    /// Playlist del catálogo (ids `pl.…`). Para las propias (`p.…`) usa [`Library::library_playlist`].
    pub async fn playlist(&self, id: &str) -> Query<(Playlist, Vec<Song>)> {
        let sf = self.storefront.clone();
        let pid = id.to_string();
        self.detail_query(PLAYLIST, id, move |a| Box::pin(async move { a.playlist(&sf, &pid).await }), |p| p.id.clone()).await
    }

    /// Playlist propia de la biblioteca (ids `p.…`). Clave de invalidación: `library_playlist:{id}`.
    pub async fn library_playlist(&self, id: &str) -> Query<(LibraryPlaylist, Vec<Song>)> {
        let pid = id.to_string();
        // Cabecera ya cacheada: evita pedir toda la lista de playlists en cada refresco.
        let hid = id.to_string();
        let header = self
            .blocking(move |c| c.get_entity::<LibraryPlaylist>(LIB_PLAYLIST, &hid).ok().flatten())
            .await
            .flatten()
            .map(|c| c.value);
        self.detail_query(
            LIB_PLAYLIST,
            id,
            move |a| {
                Box::pin(async move {
                    let songs = a.library_playlist_tracks(&pid).await?;
                    let header = match header {
                        Some(h) => h,
                        None => a
                            .library_playlists()
                            .await?
                            .into_iter()
                            .find(|p| p.id == pid)
                            .ok_or_else(|| ApiError::Parse(format!("playlist {pid} not found")))?,
                    };
                    Ok((header, songs))
                })
            },
            |p| p.id.clone(),
        )
        .await
    }

    /// Álbum por id. Los ids de biblioteca (`l.…`) se desvían a [`Library::library_album`];
    /// el resto son del catálogo. Claves de caché: `library_album:{id}` y `album:{id}`.
    pub async fn album(&self, id: &str) -> Query<(Album, Vec<Song>)> {
        if id.starts_with("l.") {
            return self.library_album(id).await;
        }
        let sf = self.storefront.clone();
        let aid = id.to_string();
        self.detail_query(ALBUM, id, move |a| Box::pin(async move { a.album(&sf, &aid).await }), |a| a.id.clone()).await
    }

    /// Álbum propio de la biblioteca (ids `l.…`), con sus pistas.
    pub async fn library_album(&self, id: &str) -> Query<(Album, Vec<Song>)> {
        let aid = id.to_string();
        self.detail_query(LIB_ALBUM, id, move |a| Box::pin(async move { a.library_album(&aid).await }), |a| a.id.clone()).await
    }

    pub async fn artist(&self, id: &str) -> Query<(Artist, Vec<Album>)> {
        let key = format!("{ARTIST}:{id}");
        let (k0, id0) = (key.clone(), id.to_string());
        let cached = self
            .blocking(move |c| {
                let e = c.get_entity::<Artist>(ARTIST, &id0).ok()??;
                let l = read_list::<Album>(c, &k0, ALBUM)?;
                Some(cache::Cached { value: (e.value, l.value), updated_at: e.updated_at.min(l.updated_at) })
            })
            .await
            .flatten();
        let sf = self.storefront.clone();
        let aid = id.to_string();
        let k = key.clone();
        swr::run(
            &self.ctx,
            &self.rt,
            key,
            self.ttl.detail,
            cached,
            Box::new(move |a| Box::pin(async move { a.artist(&sf, &aid).await })),
            Box::new(move |c, (artist, albums): &(Artist, Vec<Album>)| {
                let _ = c.transaction(|tx| {
                    for al in albums {
                        tx.put_entity(ALBUM, &al.id, al)?;
                    }
                    tx.put_entity(ARTIST, &artist.id, artist)?;
                    tx.put_list(&k, &albums.iter().map(|a| a.id.clone()).collect::<Vec<_>>())
                });
            }),
        )
    }

    pub async fn search(&self, term: &str) -> Query<SearchResults> {
        let key = format!("{SEARCH}:{term}");
        let t0 = term.to_string();
        let cached = self.blocking(move |c| c.get_entity::<SearchResults>(SEARCH, &t0).ok().flatten()).await.flatten();
        let sf = self.storefront.clone();
        let t = term.to_string();
        let t2 = term.to_string();
        swr::run(
            &self.ctx,
            &self.rt,
            key,
            self.ttl.search,
            cached,
            Box::new(move |a| Box::pin(async move { a.search(&sf, &t, SEARCH_LIMIT).await })),
            Box::new(move |c, r: &SearchResults| {
                let _ = c.transaction(|tx| {
                    put_songs(tx, &r.songs)?;
                    tx.put_entity(SEARCH, &t2, r)
                });
            }),
        )
    }

    // ---- escrituras (invalidan las listas afectadas) ----

    /// Busca un artista por nombre exacto (sin caché: es una acción puntual del usuario).
    pub async fn artist_by_name(&self, name: &str) -> Result<Option<Artist>, ApiError> {
        self.ctx.api.artist_by_name(&self.storefront, name).await
    }

    /// Busca un álbum por nombre (y artista, si no está vacío) exactos (sin caché: acción puntual).
    pub async fn album_by_name(&self, album: &str, artist: &str) -> Result<Option<Album>, ApiError> {
        self.ctx.api.album_by_name(&self.storefront, album, artist).await
    }

    /// Station de una canción (sin caché: acción puntual del usuario).
    pub async fn station_of_song(&self, id: &str) -> Result<Option<Station>, ApiError> {
        self.ctx.api.station_of_song(&self.storefront, id).await
    }

    /// Station de un artista (sin caché).
    pub async fn station_of_artist(&self, id: &str) -> Result<Option<Station>, ApiError> {
        self.ctx.api.station_of_artist(&self.storefront, id).await
    }

    /// Siguiente lote de una station (sin caché: cada llamada da canciones nuevas).
    pub async fn next_tracks(&self, station_id: &str) -> Result<Vec<Song>, ApiError> {
        self.ctx.api.next_tracks(station_id).await
    }

    pub async fn add_to_library(&self, add: LibraryAdd) -> Result<(), ApiError> {
        self.ctx.api.add_to_library(&add).await?;
        self.invalidate_added(&add);
        Ok(())
    }

    /// Marca caducadas las listas de la biblioteca afectadas por `add`. Se vuelve a llamar tras
    /// unos segundos porque Apple tarda en reflejar el alta y la primera relectura puede venir vieja.
    pub fn invalidate_added(&self, add: &LibraryAdd) {
        if !add.songs.is_empty() {
            self.ctx.swr.invalidate("library_songs");
        }
        if !add.albums.is_empty() {
            self.ctx.swr.invalidate("library_albums");
        }
        if !add.playlists.is_empty() {
            self.ctx.swr.invalidate("library_playlists");
        }
    }

    pub async fn create_playlist(
        &self,
        name: &str,
        desc: Option<&str>,
        ids: &[String],
    ) -> Result<LibraryPlaylist, ApiError> {
        let p = self.ctx.api.create_playlist(name, desc, ids).await?;
        self.ctx.swr.invalidate("library_playlists");
        Ok(p)
    }

    pub async fn add_tracks_to_playlist(&self, id: &str, ids: &[String]) -> Result<(), ApiError> {
        self.ctx.api.add_tracks_to_playlist(id, ids).await?;
        self.ctx.swr.invalidate("library_playlists");
        // Clave real de `library_playlist(id)`.
        self.ctx.swr.invalidate(&format!("{LIB_PLAYLIST}:{id}"));
        Ok(())
    }

    // ---- internos ----

    /// Guarda canciones en una transacción, fuera de los hilos asíncronos.
    pub(crate) async fn store_songs(&self, songs: Vec<Song>) {
        let _ = self.blocking(move |c| c.transaction(|tx| put_songs(tx, &songs))).await;
    }

    /// Ejecuta una lectura de caché en un hilo bloqueante. `None` si la tarea falla.
    pub(crate) async fn blocking<R: Send + 'static>(&self, f: impl FnOnce(&Cache) -> R + Send + 'static) -> Option<R> {
        let cache = self.ctx.cache.clone();
        self.rt.spawn_blocking(move || f(&cache)).await.ok()
    }

    async fn list_query<T>(
        &self,
        key: &str,
        kind: &'static str,
        ttl: Duration,
        fetch: impl FnOnce(Arc<dyn MusicApi>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<T>, ApiError>> + Send>>
            + Send
            + 'static,
        id_of: impl Fn(&T) -> String + Send + 'static,
    ) -> Query<Vec<T>>
    where
        T: Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static,
    {
        let k0 = key.to_string();
        let cached = self.blocking(move |c| read_list::<T>(c, &k0, kind)).await.flatten();
        let k = key.to_string();
        swr::run(
            &self.ctx,
            &self.rt,
            key.to_string(),
            ttl,
            cached,
            Box::new(fetch),
            Box::new(move |c, v: &Vec<T>| {
                let _ = c.transaction(|tx| {
                    for x in v {
                        tx.put_entity(kind, &id_of(x), x)?;
                    }
                    tx.put_list(&k, &v.iter().map(&id_of).collect::<Vec<_>>())
                });
            }),
        )
    }

    /// Cabecera (`kind`/`id`) + lista de canciones bajo la clave `kind:id`.
    async fn detail_query<H>(
        &self,
        kind: &'static str,
        id: &str,
        fetch: impl FnOnce(Arc<dyn MusicApi>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(H, Vec<Song>), ApiError>> + Send>>
            + Send
            + 'static,
        id_of: impl Fn(&H) -> String + Send + 'static,
    ) -> Query<(H, Vec<Song>)>
    where
        H: Clone + Send + serde::Serialize + serde::de::DeserializeOwned + 'static,
    {
        let key = format!("{kind}:{id}");
        let (k0, id0) = (key.clone(), id.to_string());
        let cached = self
            .blocking(move |c| {
                let h = c.get_entity::<H>(kind, &id0).ok()??;
                let l = read_list::<Song>(c, &k0, SONG)?;
                Some(cache::Cached { value: (h.value, l.value), updated_at: h.updated_at.min(l.updated_at) })
            })
            .await
            .flatten();
        let k = key.clone();
        swr::run(
            &self.ctx,
            &self.rt,
            key,
            self.ttl.detail,
            cached,
            Box::new(fetch),
            Box::new(move |c, (h, songs): &(H, Vec<Song>)| {
                let _ = c.transaction(|tx| {
                    put_songs(tx, songs)?;
                    tx.put_entity(kind, &id_of(h), h)?;
                    tx.put_list(&k, &songs.iter().map(|s| s.id.clone()).collect::<Vec<_>>())
                });
            }),
        )
    }
}

/// Lista de ids → entidades con una sola consulta, en orden. `None` si falta la lista o alguna entidad.
fn read_list<T: serde::de::DeserializeOwned>(c: &Cache, key: &str, kind: &str) -> Option<cache::Cached<Vec<T>>> {
    let l = c.get_list(key).ok()??;
    let items = c.get_entities::<T>(kind, &l.value).ok()?;
    let value = items.into_iter().map(|e| e.map(|e| e.value)).collect::<Option<Vec<_>>>()?;
    Some(cache::Cached { value, updated_at: l.updated_at })
}

/// Guarda cada canción como entidad `song` (y también bajo su `catalog_id`, que es lo que se reproduce).
fn put_songs(tx: &cache::Tx<'_>, songs: &[Song]) -> Result<(), cache::CacheError> {
    for s in songs {
        tx.put_entity(SONG, &s.id, s)?;
        if let Some(cid) = &s.catalog_id {
            tx.put_entity(SONG, cid, s)?;
        }
    }
    Ok(())
}
