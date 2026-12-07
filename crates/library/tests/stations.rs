mod common;
use std::sync::Arc;

use am_api::*;
use async_trait::async_trait;
use common::*;
use ::library::{Library, MusicApi};

#[tokio::test]
async fn next_tracks_devuelve_lo_del_fake() {
    let (lib, api, _d) = setup(long());
    *api.next.lock().unwrap() = vec![song("a"), song("b")];
    let v = lib.next_tracks("ra.1").await.unwrap();
    assert_eq!(v.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
}

#[tokio::test]
async fn station_of_song_y_artist_pasan_el_storefront() {
    let (lib, api, _d) = setup(long());
    assert_eq!(lib.station_of_song("123").await.unwrap().unwrap().id, "ra.123");
    assert_eq!(lib.station_of_artist("9").await.unwrap().unwrap().id, "ra.9");
    let calls = api.station_calls.lock().unwrap().clone();
    assert_eq!(calls[0], ("song".into(), "es".into(), "123".into()));
    assert_eq!(calls[1], ("artist".into(), "es".into(), "9".into()));
}

/// Fake que no implementa nada de stations: usa los valores por defecto del trait.
struct Bare;
#[async_trait]
impl MusicApi for Bare {
    async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError> { unimplemented!() }
    async fn library_albums(&self) -> Result<Vec<Album>, ApiError> { unimplemented!() }
    async fn library_songs(&self) -> Result<Vec<Song>, ApiError> { unimplemented!() }
    async fn search(&self, _: &str, _: &str, _: u32) -> Result<SearchResults, ApiError> { unimplemented!() }
    async fn album(&self, _: &str, _: &str) -> Result<(Album, Vec<Song>), ApiError> { unimplemented!() }
    async fn library_album(&self, _: &str) -> Result<(Album, Vec<Song>), ApiError> { unimplemented!() }
    async fn songs(&self, _: &str, _: &[String]) -> Result<Vec<Song>, ApiError> { unimplemented!() }
    async fn playlist(&self, _: &str, _: &str) -> Result<(Playlist, Vec<Song>), ApiError> { unimplemented!() }
    async fn artist(&self, _: &str, _: &str) -> Result<(Artist, Vec<Album>), ApiError> { unimplemented!() }
    async fn song(&self, _: &str, _: &str) -> Result<Option<Song>, ApiError> { unimplemented!() }
    async fn library_playlist_tracks(&self, _: &str) -> Result<Vec<Song>, ApiError> { unimplemented!() }
    async fn add_to_library(&self, _: &LibraryAdd) -> Result<(), ApiError> { unimplemented!() }
    async fn create_playlist(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<LibraryPlaylist, ApiError> { unimplemented!() }
    async fn add_tracks_to_playlist(&self, _: &str, _: &[String]) -> Result<(), ApiError> { unimplemented!() }
}

#[tokio::test]
async fn fake_sin_implementar_devuelve_none_y_vacio() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Arc::new(cache::Cache::open(dir.path()).unwrap());
    let lib = Library::new(Arc::new(Bare), cache, "es".into(), tokio::runtime::Handle::current());
    assert!(lib.station_of_song("1").await.unwrap().is_none());
    assert!(lib.station_of_artist("1").await.unwrap().is_none());
    assert!(lib.next_tracks("ra.1").await.unwrap().is_empty());
}
