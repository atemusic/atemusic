use std::sync::Arc;

use am_api::{AppleMusicClient, Endpoints, RecentItem};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct FakeTokens;
#[async_trait]
impl DeveloperTokenProvider for FakeTokens {
    async fn token(&self) -> Result<DevToken, AuthError> {
        Ok(DevToken { jwt: "dev.jwt.test".into(), expires_at: i64::MAX })
    }
}

fn client(server: &MockServer) -> AppleMusicClient {
    AppleMusicClient::new(
        reqwest::Client::new(),
        Arc::new(FakeTokens),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints { api: format!("{}/v1", server.uri()), play: server.uri(), ..Default::default() })
}

fn json_resp(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

#[tokio::test]
async fn recently_added_keeps_albums_and_playlists_and_follows_next() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/library/recently-added")).and(query_param("offset", "25"))
        .respond_with(json_resp(include_str!("fixtures/recently_added_p2.json")))
        .expect(1).mount(&s).await;
    Mock::given(method("GET")).and(path("/v1/me/library/recently-added")).and(query_param("limit", "25"))
        .respond_with(json_resp(include_str!("fixtures/recently_added.json")))
        .mount(&s).await;
    let items = client(&s).recently_added().await.unwrap();
    let ids: Vec<&str> = items.iter().map(RecentItem::id).collect();
    assert_eq!(ids, ["l.AbC123", "p.XyZ789", "l.Second"]);
    match &items[0] {
        RecentItem::Album(a) => {
            assert_eq!(a.name, "Nevermind");
            assert_eq!(a.catalog_id.as_deref(), Some("1440783617"));
        }
        o => panic!("{o:?}"),
    }
    assert!(matches!(items[1], RecentItem::Playlist(_)));
}

#[tokio::test]
async fn recently_played_keeps_stations_and_drops_live_ones() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/recent/played"))
        .respond_with(json_resp(include_str!("fixtures/recent_played_stations.json")))
        .expect(1).mount(&s).await;
    let items = client(&s).recently_played().await.unwrap();
    let ids: Vec<&str> = items.iter().map(RecentItem::id).collect();
    assert_eq!(ids, ["ra.1000001", "1440783617"], "la station normal y el álbum; la live fuera");
    match &items[0] {
        RecentItem::Station(st) => {
            assert_eq!(st.name, "Estación de prueba");
            assert!(!st.is_live);
        }
        o => panic!("{o:?}"),
    }
}

#[tokio::test]
async fn recently_played_keeps_playlist_details_alongside_stations() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/recent/played"))
        .respond_with(json_resp(include_str!("fixtures/recent_played.json")))
        .expect(1).mount(&s).await;
    let items = client(&s).recently_played().await.unwrap();
    assert_eq!(items.len(), 3);
    match &items[1] {
        RecentItem::Playlist(p) => assert_eq!(p.description.as_deref(), Some("Relax")),
        o => panic!("{o:?}"),
    }
    assert!(matches!(items[2], RecentItem::Station(_)));
}

#[tokio::test]
async fn recently_played_empty_body_is_empty_list() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/recent/played"))
        .respond_with(json_resp("{}")).mount(&s).await;
    assert!(client(&s).recently_played().await.unwrap().is_empty());
}

#[tokio::test]
async fn recent_pages_cut_at_max_pages_with_distinct_next() {
    let s = MockServer::start().await;
    for n in (0..6).rev() {
        let body = format!(
            r#"{{"data":[{{"id":"i{n}","type":"albums","attributes":{{"name":"A"}}}}],"next":"/v1/me/recent/played?offset={}"}}"#,
            n + 1
        );
        let m = Mock::given(method("GET")).and(path("/v1/me/recent/played"));
        let m = if n == 0 { m } else { m.and(query_param("offset", n.to_string())) };
        m.respond_with(json_resp(&body)).mount(&s).await;
    }
    let items = client(&s).recently_played().await.unwrap();
    assert_eq!(items.len(), 4, "se siguen como mucho MAX_RECENT_PAGES páginas");
}

#[tokio::test]
async fn recent_pages_stop_on_repeated_next() {
    let s = MockServer::start().await;
    let page = r#"{"data":[{"id":"x","type":"albums","attributes":{"name":"A"}}],"next":"/v1/me/recent/played"}"#;
    Mock::given(method("GET")).and(path("/v1/me/recent/played"))
        .respond_with(json_resp(page))
        .expect(1)
        .mount(&s).await;
    assert_eq!(client(&s).recently_played().await.unwrap().len(), 1);
}

#[test]
fn artwork_is_shared_by_albums_and_playlists() {
    use am_api::{Album, Artwork, Playlist};
    let art = Artwork { url: "u".into(), width: 1, height: 1 };
    let a = RecentItem::Album(Album { id: "a".into(), name: "n".into(), artist_name: "".into(), track_count: 0, artwork: Some(art.clone()), release_date: None, catalog_id: None, artist_id: None });
    let p = RecentItem::Playlist(Playlist { id: "p".into(), name: "n".into(), curator_name: None, description: None, artwork: None });
    assert_eq!(a.artwork(), Some(&art));
    assert_eq!(p.artwork(), None);
}
