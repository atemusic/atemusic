use std::sync::Arc;

use am_api::{ApiError, AppleMusicClient, Endpoints};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use wiremock::matchers::{body_json, method, path};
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
    .with_endpoints(Endpoints {
        api: format!("{}/v1", server.uri()),
        play: server.uri(),
        amp: format!("{}/amp", server.uri()),
        ..Default::default()
    })
}

fn json_resp(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

#[tokio::test]
async fn station_of_song_parses_fixture() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/catalog/es/songs/1001/station"))
        .respond_with(json_resp(include_str!("fixtures/station_song.json")))
        .mount(&server)
        .await;
    let st = client(&server).station_of_song("es", "1001").await.unwrap().unwrap();
    assert_eq!(st.id, "ra.1001");
    assert_eq!(st.name, "Song 1 Radio");
    assert_eq!(st.kind, "songSeeded");
    assert!(!st.is_live);
    assert!(st.artwork.is_some());
}

#[tokio::test]
async fn station_of_artist_parses_and_404_is_none() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/catalog/es/artists/5001/station"))
        .respond_with(json_resp(include_str!("fixtures/station_artist.json")))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/catalog/es/artists/404/station"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let c = client(&server);
    assert_eq!(c.station_of_artist("es", "5001").await.unwrap().unwrap().id, "ra.5001");
    assert!(c.station_of_artist("es", "404").await.unwrap().is_none());
}

#[tokio::test]
async fn non_station_type_is_discarded() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/catalog/es/songs/1/station"))
        .respond_with(json_resp(r#"{"data":[{"id":"9","type":"albums","attributes":{"name":"X"}}]}"#))
        .mount(&server)
        .await;
    assert!(client(&server).station_of_song("es", "1").await.unwrap().is_none());
}

#[tokio::test]
async fn next_tracks_returns_two_playable_songs() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/amp/me/stations/next-tracks/ra.1001"))
        .respond_with(json_resp(include_str!("fixtures/next_tracks.json")))
        .mount(&server)
        .await;
    let songs = client(&server).next_tracks("ra.1001").await.unwrap();
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].id, "2001");
    assert!(songs.iter().all(|s| s.playable));
}

#[tokio::test]
async fn next_tracks_empty_page_is_empty() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/amp/me/stations/next-tracks/ra.1"))
        .respond_with(json_resp(r#"{"data":[]}"#))
        .mount(&server)
        .await;
    assert!(client(&server).next_tracks("ra.1").await.unwrap().is_empty());
}

#[tokio::test]
async fn next_tracks_sends_empty_object_body() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/amp/me/stations/next-tracks/ra.1"))
        .and(body_json(serde_json::json!({})))
        .respond_with(json_resp(r#"{"data":[]}"#))
        .expect(1)
        .mount(&server)
        .await;
    client(&server).next_tracks("ra.1").await.unwrap();
}

#[tokio::test]
async fn next_tracks_403_is_not_supported() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(ResponseTemplate::new(403)).mount(&server).await;
    let e = client(&server).next_tracks("ra.1").await.unwrap_err();
    assert!(matches!(e, ApiError::NotSupported), "{e:?}");
}
