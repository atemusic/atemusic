use am_api::*;

#[test] fn picks_ctrp256() {
    let p = parse_web_playback(include_str!("fixtures/web_playback.json")).unwrap();
    assert_eq!(p.hls_url, "https://aod.itunes.apple.com/x/ctrp256.m3u8");
    assert_eq!(p.cert_url.as_deref(), Some("https://play.itunes.apple.com/cert"));
}
#[test] fn no_ctrp256_lists_flavors() {
    match parse_web_playback(include_str!("fixtures/web_playback_no_ctrp.json")) {
        Err(ApiError::FlavorUnavailable { available }) => assert_eq!(available, vec!["30:cbcp64"]),
        other => panic!("{other:?}"),
    }
}
#[test] fn user_token_errors() {
    assert!(matches!(map_status(401), Some(ApiError::UserTokenInvalid)));
    assert!(matches!(map_status(403), Some(ApiError::UserTokenInvalid)));
    assert!(matches!(map_status(429), Some(ApiError::RateLimited)));
    assert!(map_status(200).is_none());
    assert_eq!(ApiError::UserTokenInvalid.to_string(), "user token invalid or expired");
}

/// Prueba manual: ATEMUSIC_MEDIA_USER_TOKEN y ATEMUSIC_TEST_ADAM_ID.
#[tokio::test]
#[ignore]
async fn live_web_playback() {
    use std::sync::Arc;
    let http = reqwest::Client::new();
    let tokens = Arc::new(am_auth::WebTokenProvider::new(http.clone()));
    let session = am_auth::UserSession::from_env().unwrap();
    let c = AppleMusicClient::new(http, tokens, session);
    println!("storefront: {}", c.storefront().await.unwrap().id);
    let adam = std::env::var("ATEMUSIC_TEST_ADAM_ID").unwrap();
    let p = c.web_playback(&adam).await.unwrap();
    let host = p.hls_url.split('/').nth(2).unwrap_or("?");
    println!("hls host: {host}");
}

#[test] fn duration_from_metadata() {
    let p = parse_web_playback(include_str!("fixtures/web_playback.json")).unwrap();
    assert_eq!(p.duration_ms, Some(218000));
}
