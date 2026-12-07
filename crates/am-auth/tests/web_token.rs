use am_auth::*;

#[test]
fn finds_index_script() {
    let html = include_str!("fixtures/music_home.html");
    assert_eq!(find_index_script(html).as_deref(), Some("/assets/index~a1b2c3.js"));
}

#[test]
fn extracts_jwt_and_exp() {
    let jwt = extract_jwt(include_str!("fixtures/index.js")).unwrap();
    assert!(jwt.starts_with("eyJh"));
    assert_eq!(jwt_exp(&jwt).unwrap(), 1715000000);
}

#[test]
fn extracts_jwt_with_typ_header() {
    // Forma real del token web: cabecera `{"typ":"JWT",…}` → empieza por `eyJ0eXAi`.
    let js = r#"const a="eyJ0eXAiOiJKV1QiLCJhbGciOiJFUzI1NiJ9.eyJpc3MiOiJYIiwiZXhwIjoxNzE1MDAwMDAwfQ.c2ln";"#;
    let jwt = extract_jwt(js).unwrap();
    assert!(jwt.starts_with("eyJ0eXAi"));
    assert_eq!(jwt_exp(&jwt).unwrap(), 1715000000);
}

#[test]
fn bad_jwt_is_error() {
    assert!(matches!(jwt_exp("eyJhbad"), Err(AuthError::BadJwt)));
}

#[test]
fn missing_env_is_error() {
    std::env::remove_var("ATEMUSIC_MEDIA_USER_TOKEN");
    assert!(matches!(UserSession::from_env(), Err(AuthError::MissingEnv(_))));
}

#[test]
fn redacts() {
    assert_eq!(redact("abcdefghijkl"), "abcdef…");
}

#[tokio::test]
#[ignore]
async fn live_web_token() {
    let provider = WebTokenProvider::new(reqwest::Client::new());
    let tok = provider.token().await.expect("no se obtuvo el token web");
    println!("token: {}", redact(&tok.jwt));
    println!("expires_at: {}", tok.expires_at);
}
