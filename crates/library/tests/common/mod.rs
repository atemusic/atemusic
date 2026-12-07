#![allow(dead_code)]
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use am_api::*;
use async_trait::async_trait;
use ::library::{Library, MusicApi, Ttl};

#[derive(Default)]
pub struct FakeApi {
    pub calls: AtomicUsize,
    pub fail: AtomicBool,
    pub panic: AtomicBool,
    /// Con `fail`, falla con un error que no es de sesión.
    pub fail_http: AtomicBool,
    pub songs: std::sync::Mutex<Vec<Song>>,
    pub playlist_track_calls: AtomicUsize,
    /// Tamaño de cada lote pedido a `songs`.
    pub batches: std::sync::Mutex<Vec<usize>>,
    /// Ids pedidos a `songs` que no existen.
    pub unknown: std::sync::Mutex<Vec<String>>,
    /// Ids con los que se llamó a `library_album`.
    pub lib_album_ids: std::sync::Mutex<Vec<String>>,
    pub album_ids: std::sync::Mutex<Vec<String>>,
    /// Llamadas a `station_of_song`/`station_of_artist`: (método, storefront, id).
    pub station_calls: std::sync::Mutex<Vec<(String, String, String)>>,
    /// Lo que devuelve `next_tracks`.
    pub next: std::sync::Mutex<Vec<Song>>,
}

impl FakeApi {
    async fn hit(&self) -> Result<(), ApiError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        if self.panic.load(Ordering::SeqCst) {
            panic!("fallo simulado");
        }
        if self.fail.load(Ordering::SeqCst) {
            Err(if self.fail_http.load(Ordering::SeqCst) { ApiError::Http("red".into()) } else { ApiError::UserTokenInvalid })
        } else {
            Ok(())
        }
    }
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

pub fn song(id: &str) -> Song {
    Song {
        id: id.into(),
        name: format!("n{id}"),
        artist_name: "art".into(),
        album_name: "alb".into(),
        duration_ms: 1500,
        track_number: None,
        artwork: None,
        playable: true,
        catalog_id: None,
        artist_id: None,
        album_id: None,
    }
}
pub fn album(id: &str) -> Album {
    Album { id: id.into(), name: "A".into(), artist_name: "x".into(), track_count: 1, artwork: None, release_date: None, catalog_id: None, artist_id: None }
}
pub fn lib_playlist(id: &str) -> LibraryPlaylist {
    LibraryPlaylist { id: id.into(), name: "P".into(), can_edit: true, artwork: None, catalog_id: None }
}

#[async_trait]
impl MusicApi for FakeApi {
    async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError> {
        self.hit().await?;
        Ok(vec![lib_playlist("p.1")])
    }
    async fn library_albums(&self) -> Result<Vec<Album>, ApiError> {
        self.hit().await?;
        Ok(vec![album("l.1")])
    }
    async fn library_songs(&self) -> Result<Vec<Song>, ApiError> {
        self.hit().await?;
        let v = self.songs.lock().unwrap().clone();
        Ok(if v.is_empty() { vec![song("i.1")] } else { v })
    }
    async fn search(&self, _: &str, _: &str, _: u32) -> Result<SearchResults, ApiError> {
        self.hit().await?;
        Ok(SearchResults { songs: vec![song("s1")], ..Default::default() })
    }
    async fn library_album(&self, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        self.lib_album_ids.lock().unwrap().push(id.into());
        self.hit().await?;
        Ok((album(id), vec![song("i.a1"), song("i.a2"), song("i.a3")]))
    }
    async fn songs(&self, _: &str, ids: &[String]) -> Result<Vec<Song>, ApiError> {
        self.batches.lock().unwrap().push(ids.len());
        self.hit().await?;
        let unknown = self.unknown.lock().unwrap().clone();
        Ok(ids.iter().filter(|i| !unknown.contains(i)).map(|i| song(i)).collect())
    }
    async fn album(&self, _: &str, id: &str) -> Result<(Album, Vec<Song>), ApiError> {
        self.album_ids.lock().unwrap().push(id.into());
        self.hit().await?;
        Ok((album(id), vec![song("s1"), song("s2")]))
    }
    async fn playlist(&self, _: &str, id: &str) -> Result<(Playlist, Vec<Song>), ApiError> {
        self.hit().await?;
        Ok((Playlist { id: id.into(), name: "P".into(), curator_name: None, description: None, artwork: None }, vec![song("s1")]))
    }
    async fn artist(&self, _: &str, id: &str) -> Result<(Artist, Vec<Album>), ApiError> {
        self.hit().await?;
        Ok((Artist { id: id.into(), name: "x".into(), artwork: None }, vec![album("a1")]))
    }
    async fn song(&self, _: &str, id: &str) -> Result<Option<Song>, ApiError> {
        self.hit().await?;
        Ok(Some(song(id)))
    }
    async fn library_playlist_tracks(&self, _: &str) -> Result<Vec<Song>, ApiError> {
        self.playlist_track_calls.fetch_add(1, Ordering::SeqCst);
        self.hit().await?;
        Ok(vec![song("t1"), song("t2")])
    }
    async fn add_to_library(&self, _: &LibraryAdd) -> Result<(), ApiError> {
        self.hit().await
    }
    async fn create_playlist(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<LibraryPlaylist, ApiError> {
        self.hit().await?;
        Ok(lib_playlist("p.new"))
    }
    async fn add_tracks_to_playlist(&self, _: &str, _: &[String]) -> Result<(), ApiError> {
        self.hit().await
    }
    async fn station_of_song(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        self.station_calls.lock().unwrap().push(("song".into(), sf.into(), id.into()));
        Ok(Some(station(&format!("ra.{id}"))))
    }
    async fn station_of_artist(&self, sf: &str, id: &str) -> Result<Option<Station>, ApiError> {
        self.station_calls.lock().unwrap().push(("artist".into(), sf.into(), id.into()));
        Ok(Some(station(&format!("ra.{id}"))))
    }
    async fn next_tracks(&self, _: &str) -> Result<Vec<Song>, ApiError> {
        Ok(self.next.lock().unwrap().clone())
    }
}

pub fn station(id: &str) -> Station {
    Station { id: id.into(), name: "S".into(), kind: "radio".into(), is_live: false, artwork: None }
}

pub fn setup(ttl: Ttl) -> (Library, Arc<FakeApi>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cache = Arc::new(cache::Cache::open(dir.path()).unwrap());
    let api = Arc::new(FakeApi::default());
    let lib = Library::new(api.clone(), cache, "es".into(), tokio::runtime::Handle::current()).with_ttl(ttl);
    (lib, api, dir)
}

pub fn long() -> Ttl {
    Ttl { library: Duration::from_secs(600), search: Duration::from_secs(600), detail: Duration::from_secs(600) }
}
pub fn zero() -> Ttl {
    Ttl { library: Duration::ZERO, search: Duration::ZERO, detail: Duration::ZERO }
}
