use std::sync::Arc;

use am_api::{AppleMusicClient, Endpoints, Storefront};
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

async fn storefront_for(body: &str) -> Storefront {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/me/storefront"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body.to_string(), "application/json"))
        .mount(&s)
        .await;
    AppleMusicClient::new(reqwest::Client::new(), Arc::new(FakeTokens), UserSession { media_user_token: "m".into() })
        .with_endpoints(Endpoints { api: format!("{}/v1", s.uri()), play: s.uri(), ..Default::default() })
        .storefront()
        .await
        .unwrap()
}

#[tokio::test]
async fn storefront_lee_el_idioma_por_defecto() {
    let sf = storefront_for(r#"{"data":[{"id":"es","attributes":{"defaultLanguageTag":"es-ES"}}]}"#).await;
    assert_eq!(sf, Storefront { id: "es".into(), language: Some("es-ES".into()) });
}

#[tokio::test]
async fn storefront_sin_attributes_no_tiene_idioma() {
    let sf = storefront_for(r#"{"data":[{"id":"es"}]}"#).await;
    assert_eq!(sf, Storefront { id: "es".into(), language: None });
}
