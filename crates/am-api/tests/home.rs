use std::sync::Arc;

use am_api::home::{parse_recommendations, recommendation_title};
use am_api::{AppleMusicClient, Endpoints, RecentItem};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use serde_json::{json, Value};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FIXTURE: &str = include_str!("fixtures/recommendations.json");

struct FakeTokens;
#[async_trait]
impl DeveloperTokenProvider for FakeTokens {
    async fn token(&self) -> Result<DevToken, AuthError> {
        Ok(DevToken { jwt: "dev.jwt.test".into(), expires_at: i64::MAX })
    }
}

#[test]
fn title_from_object_string_or_missing() {
    assert_eq!(recommendation_title(&json!({"attributes":{"title":{"stringForDisplay":"A"}}})).as_deref(), Some("A"));
    assert_eq!(recommendation_title(&json!({"attributes":{"title":"B"}})).as_deref(), Some("B"));
    assert_eq!(recommendation_title(&json!({"attributes":{}})), None);
    assert_eq!(recommendation_title(&json!({"attributes":{"title":{"stringForDisplay":"  "}}})), None);
}

#[test]
fn parses_sections_with_fallback_and_drops_empty() {
    let page: Value = serde_json::from_str(FIXTURE).unwrap();
    let secs = parse_recommendations(&page);
    let titles: Vec<&str> = secs.iter().map(|s| s.title.as_str()).collect();
    // rec-4 (solo estaciones) se conserva; rec-5 (sin contents) se descarta.
    assert_eq!(titles, ["Hecho para ti", "Título plano", "Para ti", "Solo estaciones"]);
    let ids: Vec<&str> = secs[0].items.iter().map(RecentItem::id).collect();
    assert_eq!(ids, ["pl.u-aaa", "1000001", "ra.1"], "la station se conserva");
    assert!(matches!(secs[3].items[0], RecentItem::Station(_)));
}

#[tokio::test]
async fn recommendations_uses_amp_base() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/v1/me/recommendations"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(FIXTURE.to_string(), "application/json"))
        .expect(1).mount(&s).await;
    let c = AppleMusicClient::new(reqwest::Client::new(), Arc::new(FakeTokens), UserSession { media_user_token: "mut-test".into() })
        .with_endpoints(Endpoints { amp: format!("{}/v1", s.uri()), api: format!("{}/v1", s.uri()), play: s.uri() });
    assert_eq!(c.recommendations().await.unwrap().len(), 4);
}

#[test]
fn parse_recommendations_tolerates_missing_attributes() {
    let page: serde_json::Value = serde_json::from_str(
        r#"{"data":[{"id":"r1","type":"personal-recommendation",
            "relationships":{"contents":{"data":[{"id":"a1","type":"albums"}]}}}]}"#,
    )
    .unwrap();
    let secs = am_api::home::parse_recommendations(&page);
    assert_eq!(secs.len(), 1);
    assert_eq!(secs[0].title, am_api::home::FALLBACK_TITLE);
    assert_eq!(secs[0].items[0].id(), "a1");
    assert!(secs[0].items[0].artwork().is_none());
}
