use std::sync::Arc;

use am_api::{AppleMusicClient, Endpoints};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct FakeTokens;
#[async_trait]
impl DeveloperTokenProvider for FakeTokens {
    async fn token(&self) -> Result<DevToken, AuthError> {
        Ok(DevToken { jwt: "dev.jwt.test".into(), expires_at: i64::MAX })
    }
}

fn client(s: &MockServer) -> AppleMusicClient {
    AppleMusicClient::new(reqwest::Client::new(), Arc::new(FakeTokens), UserSession { media_user_token: "mut-test".into() })
        .with_endpoints(Endpoints { amp: format!("{}/v1", s.uri()), api: format!("{}/v1", s.uri()), play: s.uri() })
}

fn json(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json")
}

const PROFILE: &str = r#"{"data":[{"id":"x","type":"social-profiles","attributes":{"name":"Ana M","handle":"ana.m",
  "artwork":{"url":"https://is1.example/{w}x{h}.jpg","width":400,"height":400}}}]}"#;

#[tokio::test]
async fn social_profile_reads_name_handle_and_artwork_from_amp() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/social/profile")).respond_with(json(PROFILE)).expect(1).mount(&s).await;
    let p = client(&s).social_profile().await.unwrap().unwrap();
    assert_eq!(p.name, "Ana M");
    assert_eq!(p.handle.as_deref(), Some("ana.m"));
    assert_eq!(p.artwork.unwrap().url_for(64), "https://is1.example/64x64.jpg");
}

#[tokio::test]
async fn social_profile_falls_back_to_account_avatar() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/social/profile"))
        .respond_with(json(r#"{"data":[{"attributes":{"name":"Ana M","handle":"ana.m"}}]}"#)).mount(&s).await;
    Mock::given(method("GET")).and(path("/v1/me/account"))
        .respond_with(json(r#"{"data":[{"attributes":{"avatarArtwork":{"url":"https://a/{w}x{h}.png","width":100,"height":100}}}]}"#))
        .expect(1).mount(&s).await;
    let p = client(&s).social_profile().await.unwrap().unwrap();
    assert_eq!(p.artwork.unwrap().url, "https://a/{w}x{h}.png");
}

#[tokio::test]
async fn social_profile_without_profile_or_with_404_is_none() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/social/profile")).respond_with(json(r#"{"data":[]}"#)).mount(&s).await;
    assert!(client(&s).social_profile().await.unwrap().is_none());
    let s2 = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/social/profile")).respond_with(ResponseTemplate::new(404)).mount(&s2).await;
    assert!(client(&s2).social_profile().await.unwrap().is_none());
}

#[tokio::test]
async fn social_profile_auth_failure_is_an_error() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/social/profile")).respond_with(ResponseTemplate::new(401)).mount(&s).await;
    assert!(matches!(client(&s).social_profile().await, Err(am_api::ApiError::UserTokenInvalid)));
}
