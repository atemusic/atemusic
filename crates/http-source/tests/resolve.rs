mod support;

use http_source::playlist::{StreamKind, MAX_LIST_BYTES, MAX_LIST_HOPS};
use http_source::resolve::{resolve_stream, ResolveError};
use support::*;

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

async fn err(routes: Vec<(&str, Route)>, path: &str) -> ResolveError {
    let (addr, _) = serve(routes).await;
    match resolve_stream(&client(), &format!("http://{addr}{path}")).await {
        Ok(_) => panic!("se esperaba un error"),
        Err(e) => e,
    }
}

#[tokio::test]
async fn resolve_direct_audio() {
    let (route, _) = stream("audio/mpeg", None, b"abc", vec![None]);
    let (addr, _) = serve(vec![("/s", route)]).await;
    let url = format!("http://{addr}/s");
    let r = resolve_stream(&client(), &url).await.unwrap();
    assert_eq!(r.kind, StreamKind::Audio);
    assert_eq!(r.content_type.as_deref(), Some("audio/mpeg"));
    assert_eq!(r.final_url, url);
}

#[tokio::test]
async fn resolve_pls_relative_to_audio() {
    let (route, _) = stream("audio/mpeg", None, b"abc", vec![None]);
    let (addr, _) = serve(vec![
        ("/s", route),
        ("/l.pls", text("audio/x-scpls", "[playlist]\nFile1=/s\n")),
    ])
    .await;
    let r = resolve_stream(&client(), &format!("http://{addr}/l.pls"))
        .await
        .unwrap();
    assert_eq!(r.kind, StreamKind::Audio);
    assert_eq!(r.final_url, format!("http://{addr}/s"));
    assert_eq!(r.content_type.as_deref(), Some("audio/mpeg"));
}

#[tokio::test]
async fn resolve_m3u_to_audio() {
    let (route, _) = stream("audio/aac", None, b"abc", vec![None]);
    let (addr, _) = serve(vec![
        ("/s", route),
        ("/l.m3u", text("audio/x-mpegurl", "#EXTM3U\n/s\n")),
    ])
    .await;
    let r = resolve_stream(&client(), &format!("http://{addr}/l.m3u"))
        .await
        .unwrap();
    assert_eq!(r.final_url, format!("http://{addr}/s"));
    assert_eq!(r.kind, StreamKind::Audio);
}

#[tokio::test]
async fn resolve_list_to_list_to_audio_within_limit() {
    const { assert!(MAX_LIST_HOPS >= 2) };
    let (route, _) = stream("audio/mpeg", None, b"abc", vec![None]);
    let (addr, _) = serve(vec![
        ("/s", route),
        ("/b.m3u", text("audio/x-mpegurl", "/s\n")),
        ("/a.m3u", text("audio/x-mpegurl", "/b.m3u\n")),
    ])
    .await;
    let r = resolve_stream(&client(), &format!("http://{addr}/a.m3u"))
        .await
        .unwrap();
    assert_eq!(r.final_url, format!("http://{addr}/s"));
}

#[tokio::test]
async fn resolve_too_many_hops() {
    // Una cadena de MAX_LIST_HOPS + 1 listas antes del audio supera el límite.
    let n = MAX_LIST_HOPS + 1;
    let (route, _) = stream("audio/mpeg", None, b"abc", vec![None]);
    let mut owned: Vec<(String, Route)> = vec![("/s".into(), route)];
    for i in 0..n {
        let next = if i + 1 == n {
            "/s".to_string()
        } else {
            format!("/l{}.m3u", i + 1)
        };
        owned.push((
            format!("/l{i}.m3u"),
            text("audio/x-mpegurl", &format!("{next}\n")),
        ));
    }
    let routes: Vec<(&str, Route)> = owned
        .iter_mut()
        .map(|(p, r)| (p.as_str(), std::mem::replace(r, status(500))))
        .collect();
    let e = err(routes, "/l0.m3u").await;
    assert!(matches!(e, ResolveError::TooManyHops), "{e:?}");
}

#[tokio::test]
async fn resolve_empty_list() {
    let e = err(
        vec![("/l.m3u", text("audio/x-mpegurl", "#EXTM3U\n# nada\n"))],
        "/l.m3u",
    )
    .await;
    assert!(matches!(e, ResolveError::EmptyList), "{e:?}");
}

#[tokio::test]
async fn resolve_list_too_big() {
    let big = format!("/s{}\n", "x".repeat(MAX_LIST_BYTES + 1));
    let e = err(vec![("/l.m3u", text("audio/x-mpegurl", &big))], "/l.m3u").await;
    assert!(matches!(e, ResolveError::ListTooBig), "{e:?}");
}

#[tokio::test]
async fn resolve_status_404() {
    let e = err(vec![], "/nada").await;
    assert!(matches!(e, ResolveError::Status(404)), "{e:?}");
}

#[tokio::test]
async fn resolve_status_429() {
    let e = err(vec![("/s", status(429))], "/s").await;
    assert!(matches!(e, ResolveError::Status(429)), "{e:?}");
}

#[tokio::test]
async fn resolve_unsupported_type() {
    let (route, _) = stream("audio/ogg", None, b"abc", vec![None]);
    let e = err(vec![("/s", route)], "/s").await;
    assert!(matches!(e, ResolveError::Unsupported), "{e:?}");
}

#[tokio::test]
async fn resolve_generic_or_missing_type_is_other() {
    let (route, _) = stream("text/html", None, b"abc", vec![None]);
    let (addr, _) = serve(vec![("/h", route), ("/n", no_length(b"abc"))]).await;
    for (path, ct) in [("/h", Some("text/html")), ("/n", None)] {
        let r = resolve_stream(&client(), &format!("http://{addr}{path}"))
            .await
            .unwrap();
        assert_eq!(r.kind, StreamKind::Other, "{path}");
        assert_eq!(r.content_type.as_deref(), ct, "{path}");
    }
}

#[tokio::test]
async fn resolve_sends_icy_metadata_header() {
    let (addr, _) = serve(vec![("/s", require_icy("audio/mpeg", b"abc"))]).await;
    let r = resolve_stream(&client(), &format!("http://{addr}/s"))
        .await
        .unwrap();
    assert_eq!(r.kind, StreamKind::Audio);
}
