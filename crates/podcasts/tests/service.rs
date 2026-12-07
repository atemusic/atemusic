mod support;
use http_source::UrlResolver;
use podcasts::model::{show_id, track_id};
use podcasts::store::Store;
use podcasts::{NetError, Podcasts, SearchHit};
use std::sync::Arc;
use std::time::Duration;
use support::{bytes, serve, Route};

const NORMAL: &[u8] = include_bytes!("fixtures/normal.xml");
const SEARCH: &[u8] = include_bytes!("fixtures/search.json");

fn svc(addr: std::net::SocketAddr) -> (Podcasts, Arc<Store>) {
    let store = Arc::new(Store::open_in_memory().unwrap());
    let p = Podcasts::new(store.clone(), reqwest::Client::new()).with_search_base(format!("http://{addr}"));
    (p, store)
}

fn hit(addr: std::net::SocketAddr, art: Option<&str>) -> SearchHit {
    SearchHit {
        collection_id: 1,
        title: "T".into(),
        author: "A".into(),
        artwork_url: art.map(String::from),
        feed_url: format!("http://{addr}/feed.xml"),
    }
}

#[tokio::test]
async fn search_hits_local_server() {
    let (addr, _) = serve(vec![("/search?media=podcast&entity=podcast&limit=30&term=rust+lang&country=ES", bytes(SEARCH))]).await;
    let (p, _) = svc(addr);
    let hits = p.search("rust lang", "ES").await.unwrap();
    assert_eq!(hits.len(), 2);
}

#[tokio::test]
async fn subscribe_stores_show_and_episodes() {
    let (addr, _) = serve(vec![("/feed.xml", bytes(NORMAL))]).await;
    let (p, store) = svc(addr);
    let show = p.subscribe(&hit(addr, None)).await.unwrap();
    let subs = store.subscribed_shows().unwrap();
    assert_eq!(subs.len(), 1);
    assert_eq!(subs[0].id, show.id);
    assert_eq!(store.episodes(&show.id).unwrap().len(), 3);
}

#[tokio::test]
async fn subscribe_uses_hit_artwork_when_feed_has_none() {
    let xml = String::from_utf8(NORMAL.to_vec()).unwrap().replace("<itunes:image href=\"https://example.com/cover.jpg\"/>", "");
    let (addr, _) = serve(vec![("/feed.xml", bytes(xml.as_bytes()))]).await;
    let (p, _) = svc(addr);
    let show = p.subscribe(&hit(addr, Some("https://hit/art.jpg"))).await.unwrap();
    assert_eq!(show.artwork_url.as_deref(), Some("https://hit/art.jpg"));
}

#[tokio::test]
async fn refresh_failure_keeps_data() {
    let (addr, _) = serve(vec![("/feed.xml", bytes(NORMAL))]).await;
    let (p, store) = svc(addr);
    let show = p.refresh(&format!("http://{addr}/feed.xml")).await.unwrap();
    // Otro servidor que responde 500 para esa misma URL de feed.
    let (addr2, _) = serve(vec![("/feed.xml", Route::Status(500))]).await;
    let url2 = format!("http://{addr2}/feed.xml");
    let err = p.refresh(&url2).await.unwrap_err();
    assert!(matches!(err, NetError::Status(500)));
    assert_eq!(store.episodes(&show.id).unwrap().len(), 3);
}

#[tokio::test]
async fn refresh_stale_skips_errors_and_fresh() {
    let (addr, _) = serve(vec![("/feed.xml", bytes(NORMAL)), ("/bad.xml", Route::Status(500))]).await;
    let (p, store) = svc(addr);
    let show = p.subscribe(&hit(addr, None)).await.unwrap();
    let bad = format!("http://{addr}/bad.xml");
    // Suscrito roto: no debe propagar ni impedir nada.
    let parsed = podcasts::feed::parse_feed(NORMAL, &bad).unwrap();
    store.upsert_feed(&parsed).unwrap();
    store.set_subscribed(&show_id(&bad), true).unwrap();
    p.refresh_stale(Duration::from_secs(3600)).await;
    assert_eq!(store.subscribed_shows().unwrap().len(), 2);
    assert_eq!(store.episodes(&show.id).unwrap().len(), 3);
}

#[test]
fn resolver_maps_episode() {
    let store = Store::open_in_memory().unwrap();
    let f = podcasts::feed::parse_feed(NORMAL, "https://example.com/feed.xml").unwrap();
    store.upsert_feed(&f).unwrap();
    let ep = &f.episodes[0];
    let r = store.resolve(&track_id(&ep.id)).unwrap();
    assert_eq!(r.url, ep.audio_url);
    assert_eq!(r.duration_hint, ep.duration);
}

#[test]
fn resolver_ignores_apple_ids() {
    let store = Store::open_in_memory().unwrap();
    assert!(store.resolve("i.abc123").is_none());
    assert!(store.resolve("ep:inexistente").is_none());
}

#[tokio::test]
async fn refresh_keeps_hit_artwork() {
    let xml = String::from_utf8(NORMAL.to_vec()).unwrap().replace("<itunes:image href=\"https://example.com/cover.jpg\"/>", "");
    let (addr, _) = serve(vec![("/feed.xml", bytes(xml.as_bytes()))]).await;
    let (p, store) = svc(addr);
    let show = p.subscribe(&hit(addr, Some("https://hit/art.jpg"))).await.unwrap();
    let refreshed = p.refresh(&show.feed_url).await.unwrap();
    assert_eq!(store.show(&show.id).unwrap().unwrap().artwork_url.as_deref(), Some("https://hit/art.jpg"));
    assert_eq!(refreshed.artwork_url.as_deref(), Some("https://hit/art.jpg"));
}

#[tokio::test]
async fn refresh_returns_stored_show() {
    let (addr, _) = serve(vec![("/feed.xml", bytes(NORMAL))]).await;
    let (p, store) = svc(addr);
    let show = p.subscribe(&hit(addr, None)).await.unwrap();
    let refreshed = p.refresh(&show.feed_url).await.unwrap();
    assert!(refreshed.subscribed);
    assert_eq!(refreshed, store.show(&show.id).unwrap().unwrap());
}

#[tokio::test]
async fn connection_refused_is_offline() {
    // Puerto recién liberado: nadie escucha, la conexión se rechaza.
    let addr = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let (p, _) = svc(addr);
    let err = p.refresh(&format!("http://{addr}/feed.xml")).await.unwrap_err();
    assert!(matches!(err, NetError::Offline), "{err:?}");
}
