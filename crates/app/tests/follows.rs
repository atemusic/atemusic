//! Tests de `vm::follows`: cambiar suscripción/favorita con SQLite en memoria y feed en wiremock.
use app::vm::follows::{set_favorite, set_subscribed, FollowChange, SubscribeTarget};
use podcasts::model::show_id;
use podcasts::store::Store;
use podcasts::{Podcasts, SearchHit};
use std::sync::Arc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const NORMAL: &[u8] = include_bytes!("../../podcasts/tests/fixtures/normal.xml");

async fn server(status: u16) -> MockServer {
    let srv = MockServer::start().await;
    let resp = if status == 200 {
        ResponseTemplate::new(200).set_body_bytes(NORMAL.to_vec())
    } else {
        ResponseTemplate::new(status)
    };
    Mock::given(method("GET")).and(path("/feed.xml")).respond_with(resp).mount(&srv).await;
    srv
}

fn svc() -> (Podcasts, Arc<Store>) {
    let store = Arc::new(Store::open_in_memory().unwrap());
    (Podcasts::new(store.clone(), reqwest::Client::new()), store)
}

fn hit(srv: &MockServer) -> SearchHit {
    SearchHit {
        collection_id: 1,
        title: "T".into(),
        author: "A".into(),
        artwork_url: None,
        feed_url: format!("{}/feed.xml", srv.uri()),
    }
}

#[tokio::test]
async fn subscribe_from_hit_fetches_feed_and_reports_show() {
    let srv = server(200).await;
    let (p, store) = svc();
    let h = hit(&srv);
    let ch = set_subscribed(&p, SubscribeTarget::Hit(h.clone()), true).await.unwrap();
    let id = show_id(&h.feed_url);
    assert_eq!(ch, FollowChange::Show { id: id.clone(), subscribed: true });
    assert!(store.subscribed_shows().unwrap().iter().any(|s| s.id == id));
}

#[tokio::test]
async fn unsubscribe_hit_reports_false() {
    let srv = server(200).await;
    let (p, store) = svc();
    let h = hit(&srv);
    set_subscribed(&p, SubscribeTarget::Hit(h.clone()), true).await.unwrap();
    let ch = set_subscribed(&p, SubscribeTarget::Hit(h.clone()), false).await.unwrap();
    assert_eq!(ch, FollowChange::Show { id: show_id(&h.feed_url), subscribed: false });
    assert!(store.subscribed_shows().unwrap().is_empty());
}

#[tokio::test]
async fn stored_resubscribe_without_network() {
    let srv = server(200).await;
    let (p, store) = svc();
    let h = hit(&srv);
    let id = show_id(&h.feed_url);
    set_subscribed(&p, SubscribeTarget::Hit(h), true).await.unwrap();
    set_subscribed(&p, SubscribeTarget::Stored(id.clone()), false).await.unwrap();
    let before = srv.received_requests().await.unwrap().len();
    let ch = set_subscribed(&p, SubscribeTarget::Stored(id.clone()), true).await.unwrap();
    assert_eq!(ch, FollowChange::Show { id: id.clone(), subscribed: true });
    assert_eq!(srv.received_requests().await.unwrap().len(), before);
    assert!(store.subscribed_shows().unwrap().iter().any(|s| s.id == id));
}

#[tokio::test]
async fn unsubscribe_unknown_show_is_ok() {
    let (p, _) = svc();
    let ch = set_subscribed(&p, SubscribeTarget::Stored("no-existe".into()), false).await.unwrap();
    assert_eq!(ch, FollowChange::Show { id: "no-existe".into(), subscribed: false });
}

#[tokio::test]
async fn subscribe_hit_network_error_is_err() {
    let srv = server(500).await;
    let (p, store) = svc();
    let r = set_subscribed(&p, SubscribeTarget::Hit(hit(&srv)), true).await;
    assert!(r.is_err());
    assert!(store.subscribed_shows().unwrap().is_empty());
}

#[test]
fn favorite_toggle_reports_final_value() {
    let store = Arc::new(radio::store::Store::open_in_memory().unwrap());
    let r = radio::Radio::new(store.clone(), reqwest::Client::new());
    let st = radio::Station {
        id: "st1".into(),
        name: "Emisora".into(),
        url: "http://example.com/stream".into(),
        homepage: None,
        favicon_url: None,
        codec: None,
        bitrate: None,
        country: None,
        source: radio::StationSource::Url,
        favorite: false,
        added_at: 0,
    };
    let ch = set_favorite(&r, &st, true).unwrap();
    assert_eq!(ch, FollowChange::Station { id: "st1".into(), favorite: true });
    assert!(store.favorites().unwrap().iter().any(|s| s.id == "st1"));
    let ch = set_favorite(&r, &st, false).unwrap();
    assert_eq!(ch, FollowChange::Station { id: "st1".into(), favorite: false });
    assert!(store.favorites().unwrap().is_empty());
}
