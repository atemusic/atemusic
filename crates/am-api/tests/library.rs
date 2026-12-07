use std::sync::Arc;

use am_api::{ApiError, AppleMusicClient, Endpoints, LibraryAdd};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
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
async fn library_follows_pagination_and_stops_on_repeat() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/library/songs")).and(query_param("offset", "100"))
        .respond_with(json_resp(include_str!("fixtures/lib_songs_p2.json")))
        .expect(1).mount(&s).await;
    Mock::given(method("GET")).and(path("/v1/me/library/songs")).and(query_param("limit", "100"))
        .respond_with(json_resp(include_str!("fixtures/lib_songs_p1.json")))
        .mount(&s).await;
    let songs = client(&s).library_songs().await.unwrap();
    assert_eq!(songs.len(), 2);
    assert_eq!(songs[0].id, "i.aaa");
    assert_eq!(songs[0].catalog_id.as_deref(), Some("900"));
    assert_eq!(songs[1].catalog_id, None);
}

#[tokio::test]
async fn library_playlists_parse() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/library/playlists"))
        .respond_with(json_resp(include_str!("fixtures/lib_playlists.json")))
        .mount(&s).await;
    let p = client(&s).library_playlists().await.unwrap();
    assert!(p[0].can_edit && !p[1].can_edit);
    assert_eq!(p[0].catalog_id.as_deref(), Some("pl.abc"));
}

#[tokio::test]
async fn add_to_library_builds_query() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/me/library"))
        .and(query_param("ids[songs]", "1,2")).and(query_param("ids[albums]", "9"))
        .respond_with(ResponseTemplate::new(202))
        .expect(1).mount(&s).await;
    let add = LibraryAdd { songs: vec!["1".into(), "2".into()], albums: vec!["9".into()], playlists: vec![] };
    client(&s).add_to_library(&add).await.unwrap();
    let req = &s.received_requests().await.unwrap()[0];
    assert!(!req.url.query().unwrap().contains("playlists"));
}

#[tokio::test]
async fn add_to_library_empty_is_noop() {
    let s = MockServer::start().await;
    client(&s).add_to_library(&LibraryAdd::default()).await.unwrap();
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn create_playlist_body() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/me/library/playlists"))
        .and(body_json(json!({
            "attributes": {"name": "Prueba", "description": "d"},
            "relationships": {"tracks": {"data": [{"id": "1", "type": "songs"}, {"id": "2", "type": "songs"}]}}
        })))
        .respond_with(ResponseTemplate::new(201).set_body_raw(
            r#"{"data":[{"id":"p.new","attributes":{"name":"Prueba","canEdit":true}}]}"#,
            "application/json",
        ))
        .expect(1).mount(&s).await;
    let p = client(&s)
        .create_playlist("Prueba", Some("d"), &["1".into(), "2".into()])
        .await
        .unwrap();
    assert_eq!(p.id, "p.new");
}

#[tokio::test]
async fn add_tracks_body() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/me/library/playlists/p.one/tracks"))
        .and(body_json(json!({"data": [{"id": "7", "type": "songs"}]})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1).mount(&s).await;
    client(&s).add_tracks_to_playlist("p.one", &["7".into()]).await.unwrap();
}

#[tokio::test]
async fn not_editable_maps_403() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/me/library/playlists/p.two/tracks"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&s).await;
    let e = client(&s).add_tracks_to_playlist("p.two", &["7".into()]).await.unwrap_err();
    assert!(matches!(e, ApiError::NotEditable), "{e:?}");
}

#[tokio::test]
async fn library_album_with_tracks_and_pagination() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/library/albums/l.abc"))
        .respond_with(json_resp(r#"{"data":[{"id":"l.abc","attributes":{"name":"Mi álbum","artistName":"X","trackCount":2,"playParams":{"id":"l.abc","catalogId":"555"}},
          "relationships":{"tracks":{"data":[{"id":"i.1","attributes":{"name":"Uno"}}],"next":"/v1/me/library/albums/l.abc/tracks?offset=1"}}}]}"#))
        .expect(1).mount(&s).await;
    Mock::given(method("GET")).and(path("/v1/me/library/albums/l.abc/tracks"))
        .respond_with(json_resp(r#"{"data":[{"id":"i.2","attributes":{"name":"Dos"}}]}"#))
        .expect(1).mount(&s).await;
    let (a, songs) = client(&s).library_album("l.abc").await.unwrap();
    assert_eq!(a.id, "l.abc");
    assert_eq!(a.catalog_id.as_deref(), Some("555"));
    assert_eq!(songs.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["i.1", "i.2"]);
}

#[tokio::test]
async fn songs_batches_of_300_with_encoded_ids() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/es/songs"))
        .respond_with(json_resp(r#"{"data":[{"id":"x","attributes":{"name":"n"}}]}"#))
        .expect(4).mount(&s).await;
    let ids: Vec<String> = (0..650).map(|i| format!("i{i}")).collect();
    let songs = client(&s).songs("es", &ids).await.unwrap();
    assert_eq!(songs.len(), 3);
    let reqs = s.received_requests().await.unwrap();
    let counts: Vec<usize> = reqs
        .iter()
        .map(|r| r.url.query_pairs().find(|(k, _)| k == "ids").unwrap().1.split(',').count())
        .collect();
    assert_eq!(counts, [300, 300, 50]);
    let r = client(&s).songs("es", &["a&b c".into()]).await.unwrap();
    assert_eq!(r.len(), 1);
    let last = s.received_requests().await.unwrap().pop().unwrap();
    assert!(last.url.query().unwrap().contains("a%26b"), "{:?}", last.url.query());
}

#[tokio::test]
async fn songs_empty_makes_no_request() {
    let s = MockServer::start().await;
    assert!(client(&s).songs("es", &[]).await.unwrap().is_empty());
    assert!(s.received_requests().await.unwrap().is_empty());
}

/// Apple responde a `POST /me/library/playlists` con `201` y el cuerpo comprimido con gzip.
#[tokio::test]
async fn create_playlist_decodes_gzip_body() {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    enc.write_all(br#"{"data":[{"id":"p.gz","attributes":{"name":"Prueba","canEdit":true}}]}"#).unwrap();
    let gz = enc.finish().unwrap();
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/me/library/playlists"))
        .respond_with(
            ResponseTemplate::new(201)
                .insert_header("content-encoding", "gzip")
                .set_body_raw(gz, "application/json;charset=utf-8"),
        )
        .expect(1).mount(&s).await;
    let p = client(&s).create_playlist("Prueba", None, &[]).await.unwrap();
    assert_eq!(p.id, "p.gz");
}

fn amp_client(server: &MockServer) -> AppleMusicClient {
    AppleMusicClient::new(
        reqwest::Client::new(),
        Arc::new(FakeTokens),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints {
        api: format!("{}/v1", server.uri()),
        play: server.uri(),
        amp: format!("{}/amp/v1", server.uri()),
    })
}

#[tokio::test]
async fn delete_library_playlist_204_is_ok_and_uses_amp_base() {
    let s = MockServer::start().await;
    Mock::given(method("DELETE")).and(path("/amp/v1/me/library/playlists/p.abc"))
        .respond_with(ResponseTemplate::new(204)).expect(1).mount(&s).await;
    amp_client(&s).delete_library_playlist("p.abc").await.unwrap();
}

#[tokio::test]
async fn delete_library_playlist_200_is_ok() {
    let s = MockServer::start().await;
    Mock::given(method("DELETE")).and(path("/amp/v1/me/library/playlists/p.abc"))
        .respond_with(ResponseTemplate::new(200)).mount(&s).await;
    amp_client(&s).delete_library_playlist("p.abc").await.unwrap();
}

#[tokio::test]
async fn delete_library_playlist_405_and_403_are_not_supported() {
    for code in [405u16, 403] {
        let s = MockServer::start().await;
        Mock::given(method("DELETE")).respond_with(ResponseTemplate::new(code)).mount(&s).await;
        let e = amp_client(&s).delete_library_playlist("p.abc").await.unwrap_err();
        assert!(matches!(e, ApiError::NotSupported), "{code}: {e:?}");
    }
}
