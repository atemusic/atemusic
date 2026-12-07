mod common;
use common::*;
use library::Update;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[tokio::test]
async fn first_query_has_no_cache_then_fresh() {
    let (lib, api, _d) = setup(long());
    let mut q = lib.library_playlists().await;
    assert!(q.cached.is_none());
    match q.updates.recv().await {
        Some(Update::Fresh(v)) => assert_eq!(v.len(), 1),
        o => panic!("{o:?}"),
    }
    assert_eq!(api.calls(), 1);
    let q2 = lib.library_playlists().await;
    assert_eq!(q2.cached.unwrap().len(), 1);
}

#[tokio::test]
async fn fresh_cache_skips_refresh() {
    let (lib, api, _d) = setup(long());
    lib.library_albums().await.updates.recv().await.unwrap();
    let mut q = lib.library_albums().await;
    assert!(q.cached.is_some());
    assert!(q.updates.recv().await.is_none());
    assert_eq!(api.calls(), 1);
}

#[tokio::test]
async fn stale_cache_refreshes_once() {
    let (lib, api, _d) = setup(zero());
    lib.library_songs().await.updates.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let mut q = lib.library_songs().await;
    assert!(q.cached.is_some());
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert!(q.updates.recv().await.is_none());
    assert_eq!(api.calls(), 2);
}

#[tokio::test]
async fn refresh_error_keeps_stale() {
    let (lib, api, _d) = setup(zero());
    lib.library_songs().await.updates.recv().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1100)).await;
    api.fail.store(true, Ordering::SeqCst);
    let mut q = lib.library_songs().await;
    assert_eq!(q.cached.as_ref().unwrap().len(), 1);
    assert!(matches!(q.updates.recv().await, Some(Update::Failed { .. })));
    // La caché sigue ahí.
    assert_eq!(lib.library_songs().await.cached.unwrap().len(), 1);
}

#[tokio::test]
async fn concurrent_refresh_dedup() {
    let (lib, api, _d) = setup(long());
    let mut a = lib.library_playlists().await;
    let mut b = lib.library_playlists().await;
    assert!(matches!(a.updates.recv().await, Some(Update::Fresh(_))));
    assert!(matches!(b.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.calls(), 1);
}

#[tokio::test]
async fn write_invalidates_list() {
    let (lib, api, _d) = setup(long());
    lib.library_albums().await.updates.recv().await.unwrap();
    assert_eq!(api.calls(), 1);
    lib.add_to_library(am_api::LibraryAdd { albums: vec!["x".into()], ..Default::default() }).await.unwrap();
    let mut q = lib.library_albums().await;
    assert!(q.cached.is_some());
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.calls(), 3);
}

#[tokio::test]
async fn own_playlist_opens_via_library_endpoint_and_caches() {
    let (lib, api, _d) = setup(long());
    let mut q = lib.library_playlist("p.1").await;
    assert!(q.cached.is_none());
    match q.updates.recv().await {
        Some(Update::Fresh((h, songs))) => {
            assert_eq!(h.id, "p.1");
            assert_eq!(songs.len(), 2);
        }
        o => panic!("{o:?}"),
    }
    assert_eq!(api.playlist_track_calls.load(Ordering::SeqCst), 1);
    let c = lib.library_playlist("p.1").await.cached.unwrap();
    assert_eq!(c.1.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["t1", "t2"]);
}

#[tokio::test]
async fn adding_tracks_invalidates_the_real_playlist_key() {
    let (lib, api, _d) = setup(long());
    lib.library_playlist("p.1").await.updates.recv().await.unwrap();
    let n = api.playlist_track_calls.load(Ordering::SeqCst);
    // Fresca: no refresca.
    assert!(lib.library_playlist("p.1").await.updates.recv().await.is_none());
    lib.add_tracks_to_playlist("p.1", &["x".into()]).await.unwrap();
    let mut q = lib.library_playlist("p.1").await;
    assert!(q.cached.is_some());
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.playlist_track_calls.load(Ordering::SeqCst), n + 1);
}

#[tokio::test]
async fn panicking_refresh_releases_inflight_key() {
    let (lib, api, _d) = setup(long());
    api.panic.store(true, Ordering::SeqCst);
    let mut q = lib.library_albums().await;
    // El emisor se descarta: el canal se cierra sin mensajes.
    assert!(q.updates.recv().await.is_none());
    api.panic.store(false, Ordering::SeqCst);
    let mut q = lib.library_albums().await;
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.calls(), 2);
}

#[tokio::test]
async fn failed_flags_auth_only_for_invalid_session() {
    let (lib, api, _d) = setup(zero());
    api.fail.store(true, Ordering::SeqCst);
    match lib.library_songs().await.updates.recv().await {
        Some(Update::Failed { auth, .. }) => assert!(auth),
        o => panic!("{o:?}"),
    }
    api.fail_http.store(true, Ordering::SeqCst);
    match lib.library_playlists().await.updates.recv().await {
        Some(Update::Failed { auth, message }) => {
            assert!(!auth);
            assert!(message.contains("red"), "{message}");
        }
        o => panic!("{o:?}"),
    }
    // La búsqueda hereda el comportamiento.
    api.fail_http.store(false, Ordering::SeqCst);
    assert!(matches!(lib.search("x").await.updates.recv().await, Some(Update::Failed { auth: true, .. })));
}

#[tokio::test]
async fn library_album_ids_use_library_endpoint_and_separate_cache() {
    let (lib, api, _d) = setup(long());
    let (a, songs) = match lib.album("l.9").await.updates.recv().await.unwrap() {
        Update::Fresh(v) => v,
        o => panic!("{o:?}"),
    };
    assert_eq!(a.id, "l.9");
    assert_eq!(songs.len(), 3);
    assert_eq!(*api.lib_album_ids.lock().unwrap(), vec!["l.9".to_string()]);
    assert!(api.album_ids.lock().unwrap().is_empty(), "no debe ir al catálogo");
    // Segunda vez: caché fresca, sin llamadas; y el catálogo con el mismo id no la reutiliza.
    let calls = api.calls();
    assert_eq!(lib.library_album("l.9").await.cached.unwrap().1.len(), 3);
    assert_eq!(api.calls(), calls);
    let mut q = lib.album("9").await;
    assert!(q.cached.is_none());
    q.updates.recv().await;
    assert_eq!(*api.album_ids.lock().unwrap(), vec!["9".to_string()]);
}

#[tokio::test]
async fn invalidate_added_refetches_even_after_a_fresh_load() {
    // Apple tarda en reflejar el alta: la relectura inmediata deja la lista «al día» con datos
    // viejos; el refresco diferido debe poder volver a marcarla caducada.
    let (lib, api, _d) = setup(long());
    let add = am_api::LibraryAdd { albums: vec!["x".into()], ..Default::default() };
    lib.add_to_library(add.clone()).await.unwrap();
    lib.library_albums().await.updates.recv().await.unwrap();
    assert!(lib.library_albums().await.updates.recv().await.is_none(), "fresca");
    let n = api.calls();
    lib.invalidate_added(&add);
    let mut q = lib.library_albums().await;
    assert!(matches!(q.updates.recv().await, Some(Update::Fresh(_))));
    assert_eq!(api.calls(), n + 1);
}
