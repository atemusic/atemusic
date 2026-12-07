mod common;
use ::library::{HomeSection, Library, MusicApi, RecentItem, Update};
use am_api::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Default)]
struct HomeApi {
    calls: AtomicUsize,
}

#[async_trait]
impl MusicApi for HomeApi {
    async fn library_playlists(&self) -> Result<Vec<LibraryPlaylist>, ApiError> { Ok(vec![]) }
    async fn library_albums(&self) -> Result<Vec<Album>, ApiError> { Ok(vec![]) }
    async fn library_songs(&self) -> Result<Vec<Song>, ApiError> { Ok(vec![]) }
    async fn search(&self, _: &str, _: &str, _: u32) -> Result<SearchResults, ApiError> { Ok(Default::default()) }
    async fn album(&self, _: &str, _: &str) -> Result<(Album, Vec<Song>), ApiError> { Err(ApiError::NotSupported) }
    async fn library_album(&self, _: &str) -> Result<(Album, Vec<Song>), ApiError> { Err(ApiError::NotSupported) }
    async fn songs(&self, _: &str, _: &[String]) -> Result<Vec<Song>, ApiError> { Ok(vec![]) }
    async fn playlist(&self, _: &str, _: &str) -> Result<(Playlist, Vec<Song>), ApiError> { Err(ApiError::NotSupported) }
    async fn artist(&self, _: &str, _: &str) -> Result<(Artist, Vec<Album>), ApiError> { Err(ApiError::NotSupported) }
    async fn song(&self, _: &str, _: &str) -> Result<Option<Song>, ApiError> { Ok(None) }
    async fn library_playlist_tracks(&self, _: &str) -> Result<Vec<Song>, ApiError> { Ok(vec![]) }
    async fn add_to_library(&self, _: &LibraryAdd) -> Result<(), ApiError> { Ok(()) }
    async fn create_playlist(&self, _: &str, _: Option<&str>, _: &[String]) -> Result<LibraryPlaylist, ApiError> {
        Err(ApiError::NotSupported)
    }
    async fn add_tracks_to_playlist(&self, _: &str, _: &[String]) -> Result<(), ApiError> { Ok(()) }
    async fn home(&self) -> Result<Vec<HomeSection>, ApiError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![HomeSection { title: "Para ti".into(), items: vec![RecentItem::Album(common::album("a1"))] }])
    }
}

#[tokio::test]
async fn home_fetches_then_serves_cache_within_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Arc::new(cache::Cache::open(dir.path()).unwrap());
    let api = Arc::new(HomeApi::default());
    let lib = Library::new(api.clone(), cache, "es".into(), tokio::runtime::Handle::current());
    let mut q = lib.home().await;
    assert!(q.cached.is_none());
    match q.updates.recv().await {
        Some(Update::Fresh(v)) => assert_eq!(v[0].title, "Para ti"),
        o => panic!("{o:?}"),
    }
    let mut q2 = lib.home().await;
    assert_eq!(q2.cached.as_ref().unwrap().len(), 1);
    assert!(q2.updates.recv().await.is_none(), "dentro del TTL no se refresca");
    assert_eq!(api.calls.load(Ordering::SeqCst), 1);
}
