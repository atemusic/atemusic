mod common;
use ::library::{Library, MusicApi, RecentItem, Update};
use am_api::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Default)]
struct RecentApi {
    added: AtomicUsize,
    played: AtomicUsize,
}

#[async_trait]
impl MusicApi for RecentApi {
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
    async fn artist_by_name(&self, sf: &str, name: &str) -> Result<Option<Artist>, ApiError> {
        Ok((name == "Ana").then(|| Artist { id: format!("{sf}-ana"), name: name.into(), artwork: None }))
    }
    async fn album_by_name(&self, sf: &str, album: &str, artist: &str) -> Result<Option<Album>, ApiError> {
        Ok((album == "Disco" && artist == "Ana").then(|| Album { id: format!("{sf}-disco"), ..common::album("x") }))
    }
    async fn recently_added(&self) -> Result<Vec<RecentItem>, ApiError> {
        self.added.fetch_add(1, Ordering::SeqCst);
        Ok(vec![RecentItem::Album(common::album("l.1"))])
    }
    async fn recently_played(&self) -> Result<Vec<RecentItem>, ApiError> {
        self.played.fetch_add(1, Ordering::SeqCst);
        Ok(vec![RecentItem::Album(common::album("a1")), RecentItem::Album(common::album("a2"))])
    }
}

fn setup() -> (Library, Arc<RecentApi>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cache = Arc::new(cache::Cache::open(dir.path()).unwrap());
    let api = Arc::new(RecentApi::default());
    let lib = Library::new(api.clone(), cache, "es".into(), tokio::runtime::Handle::current());
    (lib, api, dir)
}

#[tokio::test]
async fn recently_added_fetches_then_serves_cache() {
    let (lib, api, _d) = setup();
    let mut q = lib.recently_added().await;
    assert!(q.cached.is_none());
    match q.updates.recv().await {
        Some(Update::Fresh(v)) => assert_eq!(v.len(), 1),
        o => panic!("{o:?}"),
    }
    let mut q2 = lib.recently_added().await;
    assert_eq!(q2.cached.as_ref().unwrap().len(), 1);
    assert!(q2.updates.recv().await.is_none(), "dentro del TTL no se refresca");
    assert_eq!(api.added.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn recently_played_is_independent_and_invalidatable() {
    let (lib, api, _d) = setup();
    lib.recently_played().await.updates.recv().await.unwrap();
    assert_eq!(api.added.load(Ordering::SeqCst), 0);
    lib.invalidate_recent_played();
    let mut q = lib.recently_played().await;
    assert_eq!(q.cached.as_ref().unwrap().len(), 2);
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.played.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn artist_by_name_goes_through_library_with_its_storefront() {
    let (lib, _api, _d) = setup();
    assert_eq!(lib.artist_by_name("Ana").await.unwrap().unwrap().id, "es-ana");
    assert!(lib.artist_by_name("Otra").await.unwrap().is_none());
}

#[tokio::test]
async fn album_by_name_goes_through_library_with_its_storefront() {
    let (lib, _api, _d) = setup();
    assert_eq!(lib.album_by_name("Disco", "Ana").await.unwrap().unwrap().id, "es-disco");
    assert!(lib.album_by_name("Disco", "Otra").await.unwrap().is_none());
}
