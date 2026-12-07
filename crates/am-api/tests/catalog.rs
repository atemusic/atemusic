use std::sync::Arc;

use am_api::{AppleMusicClient, Endpoints};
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

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

#[tokio::test]
async fn parses_search_results() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .respond_with(json(include_str!("fixtures/search.json")))
        .mount(&s).await;
    let r = client(&s).search("us", "ac dc", 25).await.unwrap();
    assert_eq!((r.songs.len(), r.albums.len(), r.artists.len(), r.playlists.len()), (2, 2, 1, 1));
    assert_eq!(r.songs[0].duration_ms, 255001);
    assert_eq!(r.songs[0].track_number, Some(1));
    let url = r.songs[0].artwork.as_ref().unwrap().url_for(300);
    assert!(url.ends_with("/300x300bb.jpg") && !url.contains('{'));
    assert_eq!(r.albums[0].release_date.as_deref(), Some("1980-07-25"));
    assert_eq!(r.albums[0].track_count, 10);
    assert_eq!(r.playlists[0].curator_name.as_deref(), Some("Apple Music Rock"));
    assert_eq!(r.playlists[0].description.as_deref(), Some("Los clásicos."));
}

#[tokio::test]
async fn unplayable_song_flagged() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .respond_with(json(include_str!("fixtures/search.json")))
        .mount(&s).await;
    let r = client(&s).search("us", "x", 25).await.unwrap();
    assert!(r.songs[0].playable);
    assert!(!r.songs[1].playable);
}

#[tokio::test]
async fn search_encodes_term() {
    for (term, raw) in [("AC/DC", "AC%2FDC"), ("Beyoncé", "Beyonc%C3%A9"), ("rock & roll", "%26")] {
        let s = MockServer::start().await;
        Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
            .and(query_param("term", term))
            .and(query_param("limit", "25"))
            .and(query_param("types", "songs,albums,artists,playlists"))
            .respond_with(json(include_str!("fixtures/search.json")))
            .expect(1)
            .mount(&s).await;
        client(&s).search("us", term, 25).await.unwrap();
        let req = &s.received_requests().await.unwrap()[0];
        let q = req.url.query().unwrap();
        assert!(q.contains(raw), "{q} no contiene {raw}");
        assert!(!q.contains("& "), "{q}");
    }
}

#[tokio::test]
async fn album_with_tracks() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/albums/2001"))
        .respond_with(json(include_str!("fixtures/album.json")))
        .mount(&s).await;
    let (a, songs) = client(&s).album("us", "2001").await.unwrap();
    assert_eq!(a.name, "Album 1");
    assert_eq!(songs.len(), 3);
}

#[tokio::test]
async fn playlist_follows_next() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/playlists/pl.x"))
        .respond_with(json(include_str!("fixtures/playlist_p1.json")))
        .mount(&s).await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/playlists/pl.x/tracks"))
        .and(query_param("offset", "100"))
        .respond_with(json(include_str!("fixtures/playlist_p2.json")))
        .expect(1)
        .mount(&s).await;
    let (p, songs) = client(&s).playlist("us", "pl.x").await.unwrap();
    assert_eq!(p.name, "Mi lista");
    assert_eq!(songs.len(), 150);
}

#[tokio::test]
async fn artist_albums() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/artists/3000"))
        .and(query_param("include", "albums"))
        .respond_with(json(include_str!("fixtures/artist.json")))
        .mount(&s).await;
    let (a, albums) = client(&s).artist("us", "3000").await.unwrap();
    assert_eq!(a.name, "AC/DC");
    assert_eq!(albums.len(), 2);
}

#[tokio::test]
async fn song_found() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/songs/1001"))
        .respond_with(json(include_str!("fixtures/song.json")))
        .expect(1)
        .mount(&s).await;
    let song = client(&s).song("us", "1001").await.unwrap().expect("canción encontrada");
    assert_eq!(song.id, "1001");
    assert_eq!(song.name, "Song 1");
    assert_eq!(song.artist_name, "AC/DC");
    assert_eq!(song.album_name, "Back in Black");
    assert_eq!(song.duration_ms, 255001);
    assert_eq!(song.track_number, Some(1));
    assert!(song.playable);
}

#[tokio::test]
async fn song_not_found_is_none() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/songs/9999"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&s).await;
    assert!(client(&s).song("us", "9999").await.unwrap().is_none());
}

#[tokio::test]
async fn parses_artist_id_from_relationships() {
    let s = MockServer::start().await;
    let body = r#"{"data":[{"id":"1001","type":"songs","attributes":{"name":"S","artistName":"AC/DC"},
      "relationships":{"artists":{"data":[{"id":"5040714","type":"artists"}]}}}]}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/songs/1001"))
        .and(query_param("include", "artists,albums"))
        .respond_with(json(body))
        .mount(&s).await;
    let song = client(&s).song("us", "1001").await.unwrap().unwrap();
    assert_eq!(song.artist_id.as_deref(), Some("5040714"));
}

#[tokio::test]
async fn parses_album_id_from_relationships() {
    let s = MockServer::start().await;
    let body = r#"{"data":[{"id":"1001","type":"songs","attributes":{"name":"S","albumName":"Back in Black"},
      "relationships":{"albums":{"data":[{"id":"1440","type":"albums"}]}}}]}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/songs/1001"))
        .and(query_param("include", "artists,albums"))
        .respond_with(json(body))
        .mount(&s).await;
    let song = client(&s).song("us", "1001").await.unwrap().unwrap();
    assert_eq!(song.album_id.as_deref(), Some("1440"));
}

#[tokio::test]
async fn album_by_name_picks_exact_match_with_artist() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"albums":{"data":[
      {"id":"1","type":"albums","attributes":{"name":"Back in Black","artistName":"Tributo"}},
      {"id":"1440","type":"albums","attributes":{"name":"back in black ","artistName":"ac/dc"}},
      {"id":"3","type":"albums","attributes":{"name":"Back in Black","artistName":"AC/DC"}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .and(query_param("types", "albums")).and(query_param("limit", "5")).and(query_param("term", "Back in Black"))
        .respond_with(json(body))
        .mount(&s).await;
    let a = client(&s).album_by_name("us", "Back in Black", "AC/DC").await.unwrap().unwrap();
    assert_eq!(a.id, "1440");
}

#[tokio::test]
async fn album_by_name_ignores_artist_when_empty() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"albums":{"data":[
      {"id":"1","type":"albums","attributes":{"name":"Disco","artistName":"Quien sea"}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search")).respond_with(json(body)).mount(&s).await;
    let a = client(&s).album_by_name("us", "disco", "").await.unwrap().unwrap();
    assert_eq!(a.id, "1");
}

#[tokio::test]
async fn album_by_name_none_without_exact_match() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"albums":{"data":[
      {"id":"1","type":"albums","attributes":{"name":"Disco","artistName":"Otro"}},
      {"id":"2","type":"albums","attributes":{"name":"Otro Disco","artistName":"X"}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search")).respond_with(json(body)).mount(&s).await;
    assert!(client(&s).album_by_name("us", "Disco", "X").await.unwrap().is_none());
}

#[tokio::test]
async fn album_by_name_none_when_no_results() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .respond_with(json(r#"{"results":{}}"#)).mount(&s).await;
    assert!(client(&s).album_by_name("us", "nada", "").await.unwrap().is_none());
}

#[tokio::test]
async fn artist_by_name_picks_exact_match_ignoring_case() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"artists":{"data":[
      {"id":"1","type":"artists","attributes":{"name":"AC/DC Tribute"}},
      {"id":"5040714","type":"artists","attributes":{"name":"ac/dc"}},
      {"id":"3","type":"artists","attributes":{"name":"AC/DC"}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .and(query_param("types", "artists")).and(query_param("limit", "5")).and(query_param("term", "AC/DC"))
        .respond_with(json(body))
        .mount(&s).await;
    let a = client(&s).artist_by_name("us", "AC/DC").await.unwrap().unwrap();
    assert_eq!(a.id, "5040714");
}

#[tokio::test]
async fn artist_by_name_none_without_exact_match() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"artists":{"data":[{"id":"1","type":"artists","attributes":{"name":"Nadie Más"}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search")).respond_with(json(body)).mount(&s).await;
    assert!(client(&s).artist_by_name("us", "nadie").await.unwrap().is_none());
}

#[tokio::test]
async fn artist_by_name_none_when_no_results() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search"))
        .respond_with(json(r#"{"results":{}}"#)).mount(&s).await;
    assert!(client(&s).artist_by_name("us", "nadie").await.unwrap().is_none());
}

#[tokio::test]
async fn search_requests_artists_relationship() {
    let s = MockServer::start().await;
    let body = r#"{"results":{"songs":{"data":[{"id":"1","type":"songs","attributes":{"name":"S"},
      "relationships":{"artists":{"data":[{"id":"77","type":"artists"}]}}}]}}}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/search")).and(query_param("include", "artists,albums"))
        .respond_with(json(body)).expect(1).mount(&s).await;
    let r = client(&s).search("us", "x", 5).await.unwrap();
    assert_eq!(r.songs[0].artist_id.as_deref(), Some("77"));
}

#[tokio::test]
async fn album_requests_artists_of_each_track() {
    let s = MockServer::start().await;
    let body = r#"{"data":[{"id":"a1","type":"albums","attributes":{"name":"A"},
      "relationships":{"tracks":{"data":[{"id":"t1","type":"songs","attributes":{"name":"T"},
        "relationships":{"artists":{"data":[{"id":"88","type":"artists"}]}}}]}}}]}"#;
    Mock::given(method("GET")).and(path("/v1/catalog/us/albums/a1")).and(query_param("include[songs]", "artists,albums"))
        .respond_with(json(body)).expect(1).mount(&s).await;
    let (_, songs) = client(&s).album("us", "a1").await.unwrap();
    assert_eq!(songs[0].artist_id.as_deref(), Some("88"));
}
