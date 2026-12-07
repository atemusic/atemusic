mod common;
use common::*;
use std::time::Duration;

#[tokio::test]
async fn track_meta_from_seen_songs() {
    let (lib, api, _d) = setup(long());
    assert!(lib.track_meta_cached("s1").is_none());
    lib.album("al1").await.updates.recv().await.unwrap();
    let before = api.calls();
    let m = lib.track_meta_cached("s1").unwrap();
    assert_eq!(m.title, "ns1");
    assert_eq!(m.duration, Duration::from_millis(1500));
    assert_eq!(api.calls(), before);
    let q = lib.album("al1").await;
    assert_eq!(q.cached.unwrap().1.len(), 2);
}

#[tokio::test]
async fn track_meta_falls_back_to_catalog() {
    let (lib, api, _d) = setup(long());
    assert_eq!(lib.track_meta("zz").await.unwrap().id, "zz");
    assert_eq!(api.calls(), 1);
    assert!(lib.track_meta_cached("zz").is_some());
}

#[tokio::test]
async fn track_meta_fetches_unseen_song() {
    let (lib, api, _d) = setup(long());
    assert_eq!(api.calls(), 0);
    let first = lib.track_meta("zz").await.unwrap();
    assert_eq!(first.id, "zz");
    assert_eq!(api.calls(), 1);
    assert!(lib.track_meta_cached("zz").is_some());
    let second = lib.track_meta("zz").await.unwrap();
    assert_eq!(second, first);
    assert_eq!(api.calls(), 1, "la segunda consulta debe salir de la caché");
}

#[tokio::test]
async fn artwork_file_serves_cached_without_network() {
    let (lib, _api, d) = setup(long());
    let c = cache::Cache::open(d.path()).unwrap();
    let art = am_api::Artwork { url: "http://invalid.invalid/{w}x{h}.jpg".into(), width: 1, height: 1 };
    let p = c.artwork().put(&art.url, 100, b"jpg").unwrap();
    assert_eq!(lib.artwork_file(&art, 100).await, Some(p));
}

fn ids(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("m{i}")).collect()
}

#[tokio::test]
async fn batch_asks_only_missing_in_one_call() {
    let (lib, api, _d) = setup(long());
    lib.album("al1").await.updates.recv().await.unwrap(); // guarda s1, s2
    let before = api.calls();
    let req = vec!["s1".to_string(), "s2".into(), "n1".into(), "n2".into(), "n1".into()];
    let m = lib.track_meta_batch(&req).await;
    assert_eq!(m.len(), 4);
    assert_eq!(api.calls(), before + 1);
    assert_eq!(*api.batches.lock().unwrap(), vec![2]);
    // Todo cacheado: ninguna petición más.
    lib.track_meta_batch(&req).await;
    assert_eq!(api.calls(), before + 1);
}

#[tokio::test]
async fn batch_of_300_goes_in_one_request_to_api_trait() {
    let (lib, api, _d) = setup(long());
    let m = lib.track_meta_batch(&ids(300)).await;
    assert_eq!(m.len(), 300);
    assert_eq!(*api.batches.lock().unwrap(), vec![300]);
}

#[tokio::test]
async fn concurrent_batches_dedup_inflight() {
    let (lib, api, _d) = setup(long());
    let v = ids(5);
    let (a, b) = tokio::join!(lib.track_meta_batch(&v), lib.track_meta_batch(&v));
    assert_eq!(a.len(), 5);
    assert_eq!(b.len(), 5, "la segunda espera a la primera y lee de caché");
    assert_eq!(api.calls(), 1);
    assert_eq!(*api.batches.lock().unwrap(), vec![5]);
}

#[tokio::test]
async fn failed_ids_wait_before_retry() {
    let (lib, api, _d) = setup(long());
    let lib = lib.with_meta_retry(Duration::from_millis(300));
    api.unknown.lock().unwrap().push("bad".into());
    let r = vec!["bad".to_string(), "ok".into()];
    let m = lib.track_meta_batch(&r).await;
    assert_eq!(m.len(), 1);
    assert_eq!(api.calls(), 1);
    assert!(lib.track_meta_batch(&r).await.contains_key("ok"));
    assert_eq!(api.calls(), 1, "bad está en espera");
    tokio::time::sleep(Duration::from_millis(350)).await;
    lib.track_meta_batch(&r).await;
    assert_eq!(api.calls(), 2);
    // Un fallo de red también marca los ids.
    api.fail.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(lib.track_meta_batch(&["z".to_string()]).await.is_empty());
    assert!(lib.track_meta_batch(&["z".to_string()]).await.is_empty());
    assert_eq!(api.calls(), 3);
}

/// Servidor HTTP mínimo que responde siempre con `body`.
async fn serve(body: Vec<u8>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else { return };
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    format!("http://{addr}")
}

fn shrink_to_4_bytes() -> std::sync::Arc<dyn Fn(Vec<u8>, u32) -> Option<Vec<u8>> + Send + Sync> {
    std::sync::Arc::new(|b, _px| Some(b[..4].to_vec()))
}

#[tokio::test]
async fn untemplated_artwork_is_shrunk_before_caching() {
    let (lib, _api, _d) = setup(long());
    let lib = lib.with_art_shrinker(shrink_to_4_bytes());
    let base = serve(vec![7u8; 1000]).await;
    let art = am_api::Artwork { url: format!("{base}/cover.jpg"), width: 0, height: 0 };
    let p = lib.artwork_file(&art, 100).await.unwrap();
    assert_eq!(std::fs::read(p).unwrap().len(), 4, "el fichero en disco debe estar ya reducido");
}

#[tokio::test]
async fn templated_artwork_is_not_touched_by_the_shrinker() {
    let (lib, _api, _d) = setup(long());
    let lib = lib.with_art_shrinker(shrink_to_4_bytes());
    let base = serve(vec![7u8; 1000]).await;
    let art = am_api::Artwork { url: format!("{base}/{{w}}x{{h}}.jpg"), width: 1, height: 1 };
    let p = lib.artwork_file(&art, 100).await.unwrap();
    assert_eq!(std::fs::read(p).unwrap().len(), 1000, "Apple Music queda igual");
}
