use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use am_auth::login::{parse_pasted_token, LoginError, LoginFlow};

const DEV: &str = "eyJ<dev>&token";

fn port_of(url: &str) -> u16 {
    url.split("127.0.0.1:").nth(1).unwrap().split('/').next().unwrap().parse().unwrap()
}
fn nonce_of(url: &str) -> String {
    url.split("n=").nth(1).unwrap().to_string()
}

/// Espera hasta `max` a que el puerto deje de aceptar conexiones.
/// tiny_http cierra el listener desde su hilo de `accept`, así que puede
/// tardar unos milisegundos tras el `shutdown`.
fn port_closes_within(port: u16, max: Duration) -> bool {
    let deadline = Instant::now() + max;
    loop {
        if TcpStream::connect(("127.0.0.1", port)).is_err() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Devuelve (estado, cabeceras en minúsculas, cuerpo).
fn http(port: u16, method: &str, path: &str, body: &str) -> (u16, String, String) {
    http_host(port, &format!("127.0.0.1:{port}"), method, path, body)
}

fn http_host(port: u16, host: &str, method: &str, path: &str, body: &str) -> (u16, String, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        s,
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_lowercase(), body.to_string())
}

#[test]
fn serves_page_with_config_and_csp() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let (st, head, body) = http(port_of(&url), "GET", &format!("/login?n={}", nonce_of(&url)), "");
    assert_eq!(st, 200);
    assert!(body.contains("id=\"cfg\""));
    assert!(body.contains("eyJ\\u003cdev\\u003e\\u0026token"), "{body}");
    assert!(!body.contains("eyJ<dev>"));
    assert!(head.contains("content-security-policy"));
    assert!(head.contains("js-cdn.music.apple.com"));
    assert!(head.contains("cache-control: no-store"));
    assert_eq!(nonce_of(&url).len(), 64);
}

#[test]
fn page_loads_musickit_before_login_js() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let (_, _, body) = http(port_of(&url), "GET", &format!("/login?n={}", nonce_of(&url)), "");
    let mk = body
        .find("<script src=\"https://js-cdn.music.apple.com/musickit/v3/musickit.js\"")
        .expect("falta la etiqueta de MusicKit v3");
    let login = body.find("<script src=\"/login.js\"").expect("falta /login.js");
    assert!(mk < login, "MusicKit debe cargarse antes de login.js");
}

#[test]
fn csp_has_musickit_directives() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let (_, head, _) = http(port_of(&url), "GET", &format!("/login?n={}", nonce_of(&url)), "");
    for d in [
        "default-src 'none'",
        "worker-src blob:",
        "https://*.mzstatic.com",
        "connect-src 'self' https://*.apple.com https://*.mzstatic.com",
        "frame-src https://*.apple.com",
        "img-src 'self' https: data:",
    ] {
        assert!(head.contains(d), "falta {d}: {head}");
    }
    assert!(!head.contains("unsafe-eval"));
    assert!(!head.contains("script-src 'unsafe-inline'"));
}

#[test]
fn page_has_origin_referrer_button_and_no_opener_headers() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let (_, head, body) = http(port_of(&url), "GET", &format!("/login?n={}", nonce_of(&url)), "");
    assert!(body.contains("<meta name=\"referrer\" content=\"origin\">"), "{body}");
    assert!(!body.contains("no-referrer"));
    assert!(body.contains("id=\"signin\""), "falta el botón de inicio de sesión");
    assert!(!head.contains("cross-origin-opener-policy"), "{head}");
    assert!(!head.contains("referrer-policy"), "{head}");
}

#[test]
fn favicon_is_204() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let (st, _, body) = http(port_of(&flow.url()), "GET", "/favicon.ico", "");
    assert_eq!(st, 204);
    assert!(body.is_empty());
}

#[test]
fn login_wrong_nonce_403() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let (st, _, body) = http(port_of(&flow.url()), "GET", "/login?n=nope", "");
    assert_eq!(st, 403);
    assert!(!body.contains(DEV));
}

#[test]
fn unknown_route_404() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let (st, _, _) = http(port_of(&flow.url()), "GET", "/otra", "");
    assert_eq!(st, 404);
}

#[test]
fn callback_rejects_bad_nonce() {
    let flow = LoginFlow::start(DEV, Duration::from_millis(600), &am_auth::login::LoginTexts::default()).unwrap();
    let port = port_of(&flow.url());
    let (st, _, _) = http(port, "POST", "/callback", r#"{"nonce":"malo","token":"abc"}"#);
    assert_eq!(st, 403);
    assert!(matches!(flow.wait(), Err(LoginError::Timeout)));
}

#[test]
fn callback_delivers_token() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let port = port_of(&url);
    let body = format!(r#"{{"nonce":"{}","token":"tok123"}}"#, nonce_of(&url));
    let t = std::thread::spawn(move || http(port, "POST", "/callback", &body).0);
    assert_eq!(flow.wait().unwrap(), "tok123");
    assert_eq!(t.join().unwrap(), 200);
}

#[test]
fn callback_empty_token_400() {
    let flow = LoginFlow::start(DEV, Duration::from_millis(500), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let body = format!(r#"{{"nonce":"{}","token":""}}"#, nonce_of(&url));
    let (st, _, _) = http(port_of(&url), "POST", "/callback", &body);
    assert_eq!(st, 400);
    assert!(matches!(flow.wait(), Err(LoginError::Timeout)));
}

#[test]
fn login_times_out() {
    let flow = LoginFlow::start(DEV, Duration::from_millis(200), &am_auth::login::LoginTexts::default()).unwrap();
    let port = port_of(&flow.url());
    assert!(matches!(flow.wait(), Err(LoginError::Timeout)));
    assert!(
        port_closes_within(port, Duration::from_secs(2)),
        "the login server port is still open 2 s after the timeout"
    );
}

#[test]
fn parse_pasted_variants() {
    assert_eq!(parse_pasted_token("abc=="), Some("abc==".into()));
    assert_eq!(parse_pasted_token("  \"abc==\"  "), Some("abc==".into()));
    assert_eq!(parse_pasted_token("media-user-token=abc=="), Some("abc==".into()));
    assert_eq!(parse_pasted_token("a=1; media-user-token=abc==; b=2"), Some("abc==".into()));
    assert_eq!(parse_pasted_token("   "), None);
    assert_eq!(parse_pasted_token("media-user-token="), None);
}

#[test]
fn second_callback_is_409() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let port = port_of(&url);
    let body = format!(r#"{{"nonce":"{}","token":"tok123"}}"#, nonce_of(&url));
    assert_eq!(http(port, "POST", "/callback", &body).0, 200);
    assert_eq!(http(port, "POST", "/callback", &body).0, 409);
    assert_eq!(flow.wait().unwrap(), "tok123");
}

#[test]
fn foreign_host_header_403() {
    let flow = LoginFlow::start(DEV, Duration::from_millis(500), &am_auth::login::LoginTexts::default()).unwrap();
    let url = flow.url();
    let port = port_of(&url);
    let path = format!("/login?n={}", nonce_of(&url));
    for host in ["evil.com", "evil.com:80", "127.0.0.1", "localhost:1"] {
        let (st, _, body) = http_host(port, host, "GET", &path, "");
        assert_eq!(st, 403, "{host}");
        assert!(!body.contains(DEV));
    }
    assert!(matches!(flow.wait(), Err(LoginError::Timeout)));
}

#[test]
fn stalled_body_does_not_block_wait() {
    let flow = LoginFlow::start(DEV, Duration::from_millis(500), &am_auth::login::LoginTexts::default()).unwrap();
    let port = port_of(&flow.url());
    // Anuncia 100 bytes y no envía ninguno; el socket queda abierto.
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        s,
        "POST /callback HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n"
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    let t0 = std::time::Instant::now();
    assert!(matches!(flow.wait(), Err(LoginError::Timeout)));
    assert!(t0.elapsed() < Duration::from_secs(2), "{:?}", t0.elapsed());
    drop(s);
}

fn texts_xx() -> am_auth::login::LoginTexts {
    am_auth::login::LoginTexts {
        lang: "xx".into(),
        title: "T<b>&".into(),
        connecting: "Conn<b>&".into(),
        button: "Btn".into(),
        failed: "Failed".into(),
        paste_hint: "Hint".into(),
        timeout: "Timeout".into(),
        no_token: "NoToken".into(),
        done: "Done".into(),
    }
}

#[test]
fn page_uses_given_texts_escaped() {
    let flow = LoginFlow::start(DEV, Duration::from_secs(5), &texts_xx()).unwrap();
    let url = flow.url();
    let (_, _, body) = http(port_of(&url), "GET", &format!("/login?n={}", nonce_of(&url)), "");
    assert!(body.contains("<html lang=\"xx\">"), "{body}");
    assert!(body.contains("<title>T&lt;b&gt;&amp;</title>"), "{body}");
    // En la configuración JSON va escapado como JSON seguro para <script>.
    assert!(body.contains("Conn\\u003cb\\u003e\\u0026"), "{body}");
    assert!(body.contains("\"done\":\"Done\""), "{body}");
    assert!(!body.contains("__LANG__") && !body.contains("__TITLE__"));
}

#[test]
fn default_texts_are_english() {
    let t = am_auth::login::LoginTexts::default();
    assert_eq!(t.lang, "en");
    assert!(t.button.contains("Apple Music"));
}
