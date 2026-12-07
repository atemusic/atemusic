use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use am_api::{ApiError, AppleMusicClient, Endpoints, LicenseRequest};
use am_auth::{AuthError, DevToken, DeveloperTokenProvider, UserSession};
use async_trait::async_trait;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

struct CountingTokens {
    invalidations: Arc<AtomicUsize>,
}

#[async_trait]
impl DeveloperTokenProvider for CountingTokens {
    async fn token(&self) -> Result<DevToken, AuthError> {
        Ok(DevToken { jwt: "dev.jwt.test".into(), expires_at: i64::MAX })
    }

    async fn invalidate(&self) {
        self.invalidations.fetch_add(1, Ordering::SeqCst);
    }
}

fn client(server: &MockServer, invalidations: Arc<AtomicUsize>) -> AppleMusicClient {
    AppleMusicClient::new(
        reqwest::Client::new(),
        Arc::new(CountingTokens { invalidations }),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints { api: format!("{}/v1", server.uri()), play: server.uri(), ..Default::default() })
}

fn storefront_ok() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(
        r#"{"data":[{"id":"es"}]}"#.to_string(),
        "application/json",
    )
}

async fn storefront_mock(server: &MockServer, template: ResponseTemplate, times: Option<u64>) {
    let mut mock = Mock::given(method("GET")).and(path("/v1/me/storefront")).respond_with(template);
    if let Some(n) = times {
        mock = mock.up_to_n_times(n);
    }
    mock.mount(server).await;
}

#[tokio::test]
async fn retries_once_on_401_after_invalidate() {
    let s = MockServer::start().await;
    let inv = Arc::new(AtomicUsize::new(0));
    storefront_mock(&s, ResponseTemplate::new(401), Some(1)).await;
    storefront_mock(&s, storefront_ok(), None).await;

    let sf = client(&s, inv.clone()).storefront().await.unwrap();

    assert_eq!(sf.id, "es");
    assert_eq!(inv.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn second_401_is_user_token_invalid() {
    let s = MockServer::start().await;
    let inv = Arc::new(AtomicUsize::new(0));
    storefront_mock(&s, ResponseTemplate::new(401), None).await;

    let err = client(&s, inv.clone()).storefront().await.unwrap_err();

    assert!(matches!(err, ApiError::UserTokenInvalid));
    assert_eq!(inv.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn honors_retry_after_on_429() {
    let s = MockServer::start().await;
    let inv = Arc::new(AtomicUsize::new(0));
    storefront_mock(
        &s,
        ResponseTemplate::new(429).insert_header("Retry-After", "1"),
        Some(1),
    )
    .await;
    storefront_mock(&s, storefront_ok(), None).await;

    let start = Instant::now();
    let sf = client(&s, inv).storefront().await.unwrap();

    assert_eq!(sf.id, "es");
    assert!(start.elapsed() >= Duration::from_secs(1), "elapsed {:?}", start.elapsed());
}

#[tokio::test]
async fn gives_up_after_three_429() {
    let s = MockServer::start().await;
    let inv = Arc::new(AtomicUsize::new(0));
    // Retry-After: 0 keeps the test fast while still exercising the retry path.
    storefront_mock(&s, ResponseTemplate::new(429).insert_header("Retry-After", "0"), None).await;

    let err = client(&s, inv).storefront().await.unwrap_err();

    assert!(matches!(err, ApiError::RateLimited));
    let received = s.received_requests().await.unwrap();
    assert_eq!(received.len(), 4, "1 intento + 3 reintentos");
}

#[tokio::test]
async fn license_not_retried_on_401() {
    let s = MockServer::start().await;
    let inv = Arc::new(AtomicUsize::new(0));
    Mock::given(method("POST"))
        .and(path("/WebObjects/MZPlay.woa/wa/acquireWebPlaybackLicense"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&s)
        .await;

    let req = LicenseRequest {
        challenge: vec![1, 2, 3],
        key_uri: "data:;base64,AAAA".into(),
        adam_id: "123".into(),
    };
    let err = client(&s, inv.clone()).acquire_license(&req).await.unwrap_err();

    assert!(matches!(err, ApiError::UserTokenInvalid));
    assert_eq!(inv.load(Ordering::SeqCst), 0, "no invalidate for license");
    let received: Vec<Request> = s.received_requests().await.unwrap();
    assert_eq!(received.len(), 1, "license POST must not be resent");
}

#[tokio::test]
async fn redirect_to_other_host_is_refused_and_not_followed() {
    let a = MockServer::start().await;
    let b = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/me/storefront"))
        .respond_with(ResponseTemplate::new(302).insert_header("Location", format!("{}/v1/me/storefront", b.uri())))
        .mount(&a)
        .await;
    Mock::given(method("GET")).respond_with(storefront_ok()).mount(&b).await;
    let c = AppleMusicClient::new(
        am_api::http_client_allowing(&a.uri()),
        Arc::new(CountingTokens { invalidations: Arc::new(AtomicUsize::new(0)) }),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints { api: format!("{}/v1", a.uri()), play: a.uri(), ..Default::default() });

    assert!(c.storefront().await.is_err());
    assert!(b.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn post_is_not_retried_after_timeout() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/me/library/playlists"))
        .respond_with(ResponseTemplate::new(201).set_delay(Duration::from_secs(2)))
        .mount(&s)
        .await;
    let http = reqwest::Client::builder().timeout(Duration::from_millis(300)).build().unwrap();
    let c = AppleMusicClient::new(
        http,
        Arc::new(CountingTokens { invalidations: Arc::new(AtomicUsize::new(0)) }),
        UserSession { media_user_token: "mut-test".into() },
    )
    .with_endpoints(Endpoints { api: format!("{}/v1", s.uri()), play: s.uri(), ..Default::default() });

    assert!(c.create_playlist("x", None, &[]).await.is_err());
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(s.received_requests().await.unwrap().len(), 1);
}
